// What each state of a run is called and drawn as. The calendar and the open run both read this table, so a state
// never has two names. A state is told by its icon and its word, never by colour alone (BH-RUN-04).

import type { IconName } from '@/components/ui';
import type { Power, Run, RunsState, RunState } from '@/types';

export const RUN_STATE: Record<RunState, { icon: IconName; word: string }> = {
    planned: { icon: 'history', word: 'Planned' },
    starting: { icon: 'refresh', word: 'Starting' },
    offered: { icon: 'plug', word: 'Waiting for your app' },
    running: { icon: 'cpu', word: 'Running' },
    waiting: { icon: 'user', word: 'Needs you' },
    handed_over: { icon: 'arrow-up', word: 'Handed over' },
    done: { icon: 'check', word: 'Done' },
    failed: { icon: 'x', word: 'Failed' },
    stopped: { icon: 'stop', word: 'Stopped' },
};

/** A neutral letter for each power, never a company's logo. */
export const POWER_MARK: Record<Power, { letter: string; word: string }> = {
    claude: { letter: 'C', word: 'Claude' },
    openai: { letter: 'O', word: 'OpenAI' },
    claude_app: { letter: 'R', word: 'Claude app routine' },
    own_app: { letter: 'A', word: 'Your own app' },
};

/** A run the server still follows: its state can change under the person's eyes. */
export function isLive(state: RunState): boolean {
    return state === 'starting' || state === 'offered' || state === 'running' || state === 'waiting';
}

/** After this long without an answer the page says that a stop is not confirmed yet. */
export const STOP_LATE_MS = 2 * 60_000;

/** The word for a run: a stop asked for but not yet confirmed is its own word. */
export function runWord({ state, stopping }: Pick<Run, 'state' | 'stopping'>): string {
    return stopping ? 'Stopping' : RUN_STATE[state].word;
}

/** Which run it is, from the slot it was coming as to the run it became: a slot by plan and day, any other run by id. */
export function runKey(run: Run): string {
    return run.slotOn === null ? (run.id ?? run.planId) : `${run.planId}@${run.slotOn}`;
}

/** A power can be chosen once its key is saved, or for the Claude app once it has a routine. */
export function isReady(runs: RunsState | null, power: Power): boolean {
    if (power === 'claude_app') return (runs?.routines.length ?? 0) > 0;
    return runs?.powers.some((each) => each.id === power && each.ready) === true;
}
