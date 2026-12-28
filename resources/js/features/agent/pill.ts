import { isBusy } from './store';
import type { AgentView } from './store';
import { asked } from './TurnView';

export type Pill = { status: 'asked' | 'working' | 'idle'; unread: boolean };

/** A question that waits for the person comes before work that goes on by itself. */
export function pillOf(view: AgentView): Pill {
    const waiting = view.turns.some((turn) => asked(turn).length > 0);
    const status = waiting ? 'asked' : view.sending || isBusy(view) ? 'working' : 'idle';
    return { status, unread: view.unread };
}
