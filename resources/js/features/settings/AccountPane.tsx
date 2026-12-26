import { router } from '@inertiajs/react';
import { useMemo, useState } from 'react';
import type { FormEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Select } from '@/components/ui/Select';
import { TextField } from '@/components/ui/TextField';
import { useToast } from '@/components/ui/Toast';
import type { User } from '@/types';
import { patchJson } from './api';
import type { FieldErrors } from './api';

function zoneOptions(current: string): { value: string; label: string }[] {
    const names = new Set<string>(['UTC', current]);
    for (const name of Intl.supportedValuesOf('timeZone')) names.add(name);
    return [...names].sort().map((name) => ({ value: name, label: name.replaceAll('_', ' ') }));
}

export function AccountPane({ user }: { user: User }) {
    const toast = useToast();
    const [name, setName] = useState(user.name);
    const [timezone, setTimezone] = useState(user.timezone);
    const [saving, setSaving] = useState(false);
    const [errors, setErrors] = useState<FieldErrors>({});
    const zones = useMemo(() => zoneOptions(user.timezone), [user.timezone]);
    const changed = name !== user.name || timezone !== user.timezone;

    async function save(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        setSaving(true);
        setErrors({});
        const result = await patchJson('/settings/account', { name, timezone });
        setSaving(false);

        if (!result.ok) {
            setErrors(result.errors);
            if (Object.keys(result.errors).length === 0) toast.show({ message: result.message });
            return;
        }
        router.replaceProp('user', (old: unknown) =>
            typeof old === 'object' && old !== null ? { ...old, name, timezone } : old,
        );
        toast.show({ message: 'Saved.' });
    }

    return (
        <div>
            <div className="mt-3 border-t border-hairline pt-5">
                <form onSubmit={(event) => void save(event)} noValidate className="flex max-w-[420px] flex-col gap-4">
                    <TextField
                        label="Name"
                        name="name"
                        autoComplete="name"
                        value={name}
                        onChange={(event) => setName(event.target.value)}
                        error={errors.name}
                    />
                    <div className="flex flex-col gap-1.5">
                        <span className="text-ui font-medium">Email</span>
                        <p className="flex h-9 items-center text-ui text-secondary">{user.email}</p>
                        <span className="text-small text-secondary">Your email cannot be changed here.</span>
                    </div>
                    <Select
                        label="Time zone"
                        name="timezone"
                        options={zones}
                        value={timezone}
                        onChange={(event) => setTimezone(event.target.value)}
                        error={errors.timezone}
                    />
                    <div>
                        <Button type="submit" variant="primary" loading={saving} disabled={!changed}>
                            Save changes
                        </Button>
                    </div>
                </form>
            </div>
            <div className="mt-8 border-t border-hairline pt-5">
                <Button onClick={() => router.post('/logout')}>Sign out</Button>
            </div>
        </div>
    );
}
