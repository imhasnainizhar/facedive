import { useContext, useRef, useState } from 'react';
import { Button } from '@/components/ui/Button';
import { TextField } from '@/components/ui/TextField';
import { billingWall } from '@/features/billing/access';
import { PlanNotice } from '@/features/billing/NeedsPro';
import { runsApi } from '@/features/runs/api';
import type { Routine } from '@/types';
import { Card, SaveBar } from './kit';
import { LeaveGuard, useUnsaved } from './unsaved';

type Props = { onSaved: (routine: Routine) => void; onPlan: () => void };

export function RoutineForm({ onSaved, onPlan }: Props) {
    const [name, setName] = useState('');
    const [routineId, setRoutineId] = useState('');
    const [token, setToken] = useState('');
    const [saving, setSaving] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});
    const [general, setGeneral] = useState<{ message: string; code: string | null } | null>(null);
    const form = useRef<HTMLFormElement>(null);
    const guard = useContext(LeaveGuard);
    const typed = name !== '' || routineId !== '' || token !== '';

    useUnsaved(typed && !saving, () => {
        setName('');
        setRoutineId('');
        setToken('');
        setErrors({});
        setGeneral(null);
    });

    async function save() {
        if (saving) return;
        setSaving(true);
        setErrors({});
        setGeneral(null);
        const answered = guard?.sending();
        const result = await runsApi.saveRoutine({
            name: name.trim(),
            routineId: routineId.trim(),
            token: token.trim(),
        });
        setSaving(false);
        if (!result.ok) {
            const found = result.errors ?? {};
            const fields = {
                ...(found.name === undefined ? {} : { name: found.name }),
                ...(found.routine_id === undefined && found.routineId === undefined
                    ? {}
                    : { routineId: found.routine_id ?? found.routineId ?? '' }),
                ...(found.token === undefined ? {} : { token: found.token }),
            };
            setErrors(fields);
            if (Object.keys(fields).length === 0) setGeneral(result);
            // The first field that was refused takes the focus; the token stays as it was typed.
            setTimeout(() => form.current?.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus(), 0);
            answered?.(false);
            return;
        }
        onSaved(result.value);
        setName('');
        setRoutineId('');
        setToken('');
        answered?.(true);
        // The save bar and its button go with what was typed; the focus goes back to the first field.
        setTimeout(() => {
            if (document.activeElement === document.body) form.current?.querySelector('input')?.focus();
        }, 0);
    }

    const wall = billingWall(general?.code);

    return (
        <form
            ref={form}
            noValidate
            onSubmit={(event) => {
                event.preventDefault();
                void save();
            }}
        >
            <Card title="Connect a routine">
                <ol className="flex list-decimal flex-col gap-1 py-4 pl-5 text-ui text-secondary">
                    <li>In Claude, create a routine and add an API trigger to it.</li>
                    <li>Write its prompt so that it carries out the text it is sent.</li>
                    <li>Copy the routine id and the token Claude shows you.</li>
                    <li>Paste them here.</li>
                </ol>
                <div className="flex flex-col gap-3 py-4">
                    <TextField
                        label="Name"
                        name="routine-name"
                        autoComplete="off"
                        maxLength={80}
                        readOnly={saving}
                        value={name}
                        error={errors.name}
                        onChange={(event) => {
                            setName(event.target.value);
                            setErrors(({ name: _gone, ...rest }) => rest);
                        }}
                    />
                    <TextField
                        label="Routine id"
                        name="routine-id"
                        autoComplete="off"
                        autoCapitalize="off"
                        spellCheck={false}
                        readOnly={saving}
                        value={routineId}
                        hint="It starts with trig_. You can paste the whole address."
                        error={errors.routineId}
                        onChange={(event) => {
                            setRoutineId(event.target.value);
                            setErrors(({ routineId: _gone, ...rest }) => rest);
                        }}
                    />
                    <TextField
                        label="Token"
                        name="routine-token"
                        type="password"
                        autoComplete="new-password"
                        autoCapitalize="off"
                        spellCheck={false}
                        readOnly={saving}
                        value={token}
                        error={errors.token}
                        onChange={(event) => {
                            setToken(event.target.value);
                            setErrors(({ token: _gone, ...rest }) => rest);
                        }}
                    />
                    {general === null ? null : wall !== null ? (
                        <PlanNotice wall={wall} onPlan={onPlan} />
                    ) : (
                        <p role="alert" className="text-small text-danger">
                            {general.message}
                        </p>
                    )}
                </div>
            </Card>
            {typed || saving ? (
                <SaveBar>
                    <Button
                        type="submit"
                        variant="primary"
                        loading={saving}
                        disabled={name.trim() === '' || routineId.trim() === '' || token.trim() === ''}
                    >
                        Save routine
                    </Button>
                </SaveBar>
            ) : null}
        </form>
    );
}
