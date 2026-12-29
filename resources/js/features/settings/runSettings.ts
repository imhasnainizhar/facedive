import { router } from '@inertiajs/react';
import { isPower, isRoutine } from '@/features/runs/api';
import { isRecord, loadPageProps } from '@/lib/http';
import type { Routine, RunsState } from '@/types';

export type Powers = RunsState['powers'];

const isPowers = (value: unknown): value is Powers =>
    Array.isArray(value) &&
    value.every((power) => isRecord(power) && isPower(power.id) && typeof power.ready === 'boolean');

export async function loadRunSettings(
    version: string | null,
): Promise<{ ok: true; routines: Routine[]; powers: Powers | null } | { ok: false; message: string }> {
    const result = await loadPageProps('/settings/runs', version);
    if (!result.ok) return { ok: false, message: result.message };
    const props = result.value;
    const settings = isRecord(props.runSettings) ? props.runSettings : null;
    const routines = settings?.routines;
    if (!Array.isArray(routines) || !routines.every(isRoutine)) {
        return { ok: false, message: 'Something went wrong. Please try again.' };
    }
    const shared = isRecord(props.runs) ? props.runs.powers : null;
    return { ok: true, routines, powers: isPowers(shared) ? shared : null };
}

export function shareRoutines(routines: Routine[]) {
    router.replaceProp('runs', (old: unknown) =>
        isRecord(old) ? { ...old, routines: routines.map(({ id, name }) => ({ id, name })) } : old,
    );
}
