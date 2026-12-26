// What each state of a run is called and drawn as. The calendar and the open run both read this table, so a state
// never has two names. A state is told by its icon and its word, never by colour alone (BH-RUN-04).

import type { IconName } from '@/components/ui';
import type { Power, Run, RunState } from '@/types';

export const RUN_STATE: Record<RunState, { icon: IconName; word: string }> = {
    planned: { icon: 'history', word: 'Planned' },
    starting: { icon: 'refresh', word: 'Starting' },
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
};

/** A run the server still follows: its state can change under the person's eyes. */
export function isLive(state: RunState): boolean {
    return state === 'starting' || state === 'running' || state === 'waiting';
}

/** The word for a run: a stop asked for but not yet confirmed is its own word. */
export function runWord({ state, stopping }: Pick<Run, 'state' | 'stopping'>): string {
    return stopping ? 'Stopping' : RUN_STATE[state].word;
}
