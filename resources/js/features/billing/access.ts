import { usePage } from '@inertiajs/react';
import type { SharedProps } from '@/types';

/** A Basic person on the platform: what needs Pro says so. Never true in self-host, where `plan` is null. */
export function useNeedsPro(): boolean {
    const { mode, user } = usePage<SharedProps>().props;
    return mode === 'platform' && user?.plan === 'basic';
}
