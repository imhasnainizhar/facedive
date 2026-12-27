import { useState } from 'react';
import type { MemoryValues } from './drafts';
import { Button } from '@/components/ui/Button';
import { Select } from '@/components/ui/Select';
import { TextField } from '@/components/ui/TextField';
import type { FieldErrors } from '@/lib/http';

export type MemoryFormProps = {
    values: MemoryValues;
    onChange: (values: MemoryValues) => void;
    /** Sends what was typed; returns the sentences for the fields when it was refused. */
    onSave: () => Promise<FieldErrors | null>;
    onCancel: () => void;
    /** Not for a form that comes back with its section: the focus stays where the person put it. */
    autoFocus: boolean;
};

export function MemoryForm({
    values,
    onChange,
    onSave,
    onCancel,
    autoFocus,
    submitLabel,
}: MemoryFormProps & { submitLabel: string }) {
    const [errors, setErrors] = useState<FieldErrors>({});
    const [saving, setSaving] = useState(false);
    const episode = values.kind === 'episode';
    const complete = values.text.trim() !== '' && (!episode || values.happenedOn !== '');

    async function save() {
        if (!complete || saving) return;
        setSaving(true);
        setErrors({});
        const refused = await onSave();
        setSaving(false);
        if (refused !== null) setErrors(refused);
    }

    return (
        <form
            noValidate
            onSubmit={(event) => {
                event.preventDefault();
                void save();
            }}
            className="flex flex-col gap-3 py-3"
        >
            <Select
                label="Kind"
                disabled={saving}
                value={values.kind}
                options={[
                    { value: 'preference', label: 'Preference: something that lasts' },
                    { value: 'episode', label: 'Episode: something on one day' },
                ]}
                error={errors.kind}
                onChange={(event) =>
                    onChange({ ...values, kind: event.target.value === 'episode' ? 'episode' : 'preference' })
                }
            />
            <TextField
                label="What to remember"
                autoComplete="off"
                autoFocus={autoFocus}
                maxLength={300}
                readOnly={saving}
                value={values.text}
                error={errors.text}
                onChange={(event) => onChange({ ...values, text: event.target.value })}
            />
            {episode ? (
                <TextField
                    label="Day"
                    type="date"
                    readOnly={saving}
                    value={values.happenedOn}
                    error={errors.happenedOn}
                    onChange={(event) => onChange({ ...values, happenedOn: event.target.value })}
                />
            ) : null}
            {errors.memory === undefined ? null : (
                <p role="alert" className="text-small text-danger">
                    {errors.memory}
                </p>
            )}
            <div className="flex gap-2">
                <Button type="submit" loading={saving} disabled={!complete}>
                    {submitLabel}
                </Button>
                <Button variant="text" disabled={saving} onClick={onCancel}>
                    Cancel
                </Button>
            </div>
        </form>
    );
}
