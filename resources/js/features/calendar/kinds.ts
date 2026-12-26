// The kinds of thing on the calendar, in one place. A new kind (a suggestion, later) is added here and the compiler
// points at every spot that has to learn about it. Kinds are told apart by icon and words, never by colour alone.

import type { Event } from '@/types';

export type ItemKind = 'task' | 'event';

export const KIND_LABEL: Record<ItemKind, string> = {
    task: 'Task',
    event: 'Event',
};

/** What a screen reader hears before the title: Google events say so, since people cannot change them here. */
export function kindName(kind: ItemKind, source: Event['source'] | null): string {
    if (kind === 'event' && source === 'google') return 'Google Calendar event';
    return KIND_LABEL[kind];
}
