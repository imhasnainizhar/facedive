import { router } from '@inertiajs/react';
import { useContext, useEffect, useId, useMemo, useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { SelectControl } from '@/components/ui/Select';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { useToast } from '@/components/ui/Toast';
import { cx } from '@/components/ui/cx';
import type { User } from '@/types';
import { patchJson } from './api';
import type { FieldErrors } from './api';
import { CARD, Card, FOCUS_RING, RowText, SETTING_ROW, SaveBar, SavedMark } from './kit';
import { LeaveGuard, useUnsaved } from './unsaved';

function zoneOptions(current: string): { value: string; label: string }[] {
    const names = new Set<string>(['UTC', current]);
    for (const name of Intl.supportedValuesOf('timeZone')) names.add(name);
    return [...names].sort().map((name) => ({ value: name, label: name.replaceAll('_', ' ') }));
}

export function AccountPane({ user }: { user: User }) {
    const toast = useToast();
    const [name, setName] = useState(user.name);
    const [timezone, setTimezone] = useState(user.timezone);
    // What a save under way carries; only what differs from it is still unsaved.
    const [sent, setSent] = useState<{ name: string; timezone: string } | null>(null);
    const saving = sent !== null;
    const kept = sent ?? user;
    const [saved, setSaved] = useState(false);
    const [errors, setErrors] = useState<FieldErrors>({});
    const zones = useMemo(() => zoneOptions(user.timezone), [user.timezone]);
    const changed = name !== user.name || timezone !== user.timezone;
    const nameId = useId();
    const zoneId = useId();
    const form = useRef<HTMLFormElement>(null);
    const guard = useContext(LeaveGuard);

    useUnsaved(
        name !== kept.name || timezone !== kept.timezone,
        () => {
            setName(user.name);
            setTimezone(user.timezone);
            setErrors({});
        },
        'account',
    );

    // The save bar and its button are gone once saved.
    useEffect(() => {
        if (saved && !changed && document.activeElement === document.body) form.current?.focus();
    }, [saved, changed]);

    async function save(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!changed || saving) return;
        setSent({ name, timezone });
        setSaved(false);
        setErrors({});
        const answered = guard?.sending('account');
        const result = await patchJson('/settings/account', { name, timezone });
        setSent(null);

        if (!result.ok) {
            setErrors(result.errors);
            if (Object.keys(result.errors).length === 0) toast.show({ message: result.message });
            answered?.(false);
            return;
        }
        router.replaceProp('user', (old: unknown) =>
            typeof old === 'object' && old !== null ? { ...old, name, timezone } : old,
        );
        setSaved(true);
        answered?.(true);
    }

    function signOut() {
        guard?.forget();
        router.post('/logout');
    }

    return (
        <div>
            <form
                ref={form}
                tabIndex={-1}
                onSubmit={(event) => void save(event)}
                noValidate
                className={cx('rounded-card', FOCUS_RING)}
            >
                <div className={cx('mt-4 divide-y divide-hairline px-4 py-1 sm:px-5', CARD)}>
                    <div className={SETTING_ROW}>
                        <div className="sm:pt-1.5">
                            <label htmlFor={nameId} className="text-ui font-medium">
                                Name
                            </label>
                        </div>
                        <div className="flex flex-col gap-1.5">
                            <input
                                id={nameId}
                                name="name"
                                autoComplete="name"
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                aria-invalid={errors.name ? true : undefined}
                                aria-describedby={errors.name ? `${nameId}-error` : undefined}
                                className={FIELD_CLASSES}
                            />
                            {errors.name ? (
                                <p id={`${nameId}-error`} className="text-small text-danger">
                                    {errors.name}
                                </p>
                            ) : null}
                        </div>
                    </div>
                    <div className={SETTING_ROW}>
                        <RowText label="Email" help="Your email cannot be changed here." />
                        <p className="flex min-h-9 items-center text-ui text-secondary wrap-anywhere">{user.email}</p>
                    </div>
                    <div className={SETTING_ROW}>
                        <div className="sm:pt-1.5">
                            <label htmlFor={zoneId} className="text-ui font-medium">
                                Time zone
                            </label>
                        </div>
                        <div className="flex flex-col gap-1.5">
                            <SelectControl
                                id={zoneId}
                                name="timezone"
                                options={zones}
                                value={timezone}
                                onChange={(event) => setTimezone(event.target.value)}
                                aria-invalid={errors.timezone ? true : undefined}
                                aria-describedby={errors.timezone ? `${zoneId}-error` : undefined}
                                className={FIELD_CLASSES}
                            />
                            {errors.timezone ? (
                                <p id={`${zoneId}-error`} className="text-small text-danger">
                                    {errors.timezone}
                                </p>
                            ) : null}
                        </div>
                    </div>
                </div>
                <div className="mt-2 flex justify-end">
                    <SavedMark shown={saved && !changed} />
                </div>
                {changed || saving ? (
                    <SaveBar>
                        <span className="flex-1 text-ui text-secondary">Unsaved changes</span>
                        <Button type="submit" variant="primary" loading={saving}>
                            Save changes
                        </Button>
                    </SaveBar>
                ) : null}
            </form>
            <Card>
                <div className="flex items-center gap-4 py-4">
                    <div className="flex-1">
                        <RowText label="Sign out" help="Leave Facedive on this device." />
                    </div>
                    <Button onClick={signOut}>Sign out</Button>
                </div>
            </Card>
        </div>
    );
}
