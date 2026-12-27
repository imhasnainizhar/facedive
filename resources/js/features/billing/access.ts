import { usePage } from '@inertiajs/react';
import type { SettingsSection } from '@/features/settings/SettingsDialog';
import type { Mode, Plan, SharedProps } from '@/types';

/** A Basic person on the platform: what needs Pro says so. Never true in self-host, where `plan` is null. */
export const needsPro = (mode: Mode, plan: Plan | null | undefined): boolean => mode === 'platform' && plan === 'basic';

/** On the platform the AI runs on Facedive's keys: nobody enters one, names a model or runs a local server. */
export const asksForKeys = (mode: Mode): boolean => mode !== 'platform';

export function useNeedsPro(): boolean {
    const { mode, user } = usePage<SharedProps>().props;
    return needsPro(mode, user?.plan);
}

export function useAsksForKeys(): boolean {
    return asksForKeys(usePage<SharedProps>().props.mode);
}

/** Whether Settings lists a section. A Basic person keeps the places that hold what they had, but not the AI's. */
export function sectionShown(section: SettingsSection, props: SharedProps): boolean {
    const { mode, user, agent, runs, connections } = props;
    const basic = needsPro(mode, user?.plan);
    if (section === 'plan') return mode === 'platform';
    if (section === 'ai') return agent !== null && !basic;
    if (section === 'memory') return agent !== null || basic;
    if (section === 'runs') return runs !== null || basic;
    if (section === 'apps') return connections !== null || basic;
    return true;
}

export type Wall = { sentence: string; button: 'See Pro' | 'Buy credits' };

/**
 * What the plan or the money stops, from the code of a refused request, a turn's notice or a run's reason. Null for
 * every other code, which keeps the server's own words.
 */
export function billingWall(
    code: string | null | undefined,
    where: 'request' | 'turn' | 'run' = 'request',
): Wall | null {
    if (code === 'pro_only') return { sentence: 'This is part of Pro.', button: 'See Pro' };
    if (code === 'needs_pro') {
        if (where === 'turn') return { sentence: 'This needs Pro, so the answer stops here.', button: 'See Pro' };
        return { sentence: 'This run did not start because agent runs are part of Pro.', button: 'See Pro' };
    }
    if (code !== 'no_money') return null;
    const sentence =
        where === 'turn'
            ? 'The AI usage and credit are used up, so the answer stops here.'
            : 'There is not enough AI usage or credit left for this.';
    return { sentence, button: 'Buy credits' };
}
