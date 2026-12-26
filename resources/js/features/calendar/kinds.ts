// The kinds of thing on the calendar, in one table. A new kind (a suggestion, an agent run) is an entry here, one in
// itemApi and one in KIND_ROWS; the compiler asks for each. Kinds are told apart by icon and words, never by colour
// alone (BH-EVT-04).

import type { IconName } from '@/components/ui';
import { eventForm, taskForm } from './form';
import type { KindForm } from './form';
import { TAG_TINT } from './tints';
import type { Event, Task } from '@/types';

export type ItemOf = { task: Task; event: Event };
export type ItemKind = keyof ItemOf;
export type ItemRef = { kind: ItemKind; id: string };

type Kind<K extends ItemKind> = {
    label: string;
    /** Counts towards the monthly limit (BR-TSK-08, BR-EVT-03). */
    counted: boolean;
    /** What a screen reader hears before the title. */
    spokenName: (item: ItemOf[K]) => string;
    /** The sign on its block; null for a kind that has a checkbox there. */
    icon: (item: ItemOf[K]) => IconName | null;
    /** The background of its block. */
    look: (item: ItemOf[K]) => string;
    readOnly: (item: ItemOf[K]) => boolean;
    form: KindForm<K>;
};

export const KINDS: { [K in ItemKind]: Kind<K> } = {
    task: {
        label: 'Task',
        counted: true,
        spokenName: () => 'Task',
        icon: () => null,
        look: (task) => {
            if (task.status === 'done') return 'bg-white/[.05]';
            return task.tag === null ? 'bg-tint-grey' : TAG_TINT[task.tag];
        },
        readOnly: () => false,
        form: taskForm,
    },
    event: {
        label: 'Event',
        counted: false,
        spokenName: (event) => (event.source === 'google' ? 'Google Calendar event' : 'Event'),
        icon: (event) => (event.source === 'google' ? 'refresh' : 'calendar'),
        look: () => 'bg-white/[.09]',
        readOnly: (event) => event.source === 'google',
        form: eventForm,
    },
};
