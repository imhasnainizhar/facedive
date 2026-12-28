import type { Mode } from '@/types';

/** The label of the sign-up button: self-host has no plans, so it never says "free". */
export function signUpLabel(mode: Mode): string {
    return mode === 'platform' ? 'Start free' : 'Get started';
}
