// The kinds of thing on the calendar, in one table. A new kind (a suggestion, an agent run) is an entry here, one in
// itemApi and one in KIND_ROWS; the compiler asks for each. Kinds are told apart by icon and words, never by colour
// alone (BH-EVT-04).

import type { IconName } from '@/components/ui';
import { POWER_MARK, RUN_STATE, runWord } from '@/features/runs/state';
import { eventForm, taskForm } from './form';
import type { KindForm } from './form';
import { TAG_TINT } from './tints';
import { cleanName } from '@/lib/text';
import type { Event, Reported, Run, Task } from '@/types';

export { runKey } from '@/features/runs/state';

export type ItemOf = { task: Task; event: Event };
export type ItemKind = keyof ItemOf;
/**
 * What a block on the calendar can be: a run, a reported schedule and a suggestion are shown beside the items but are
 * not ones (they are not edited or dragged).
 */
export type CalendarKind = ItemKind | 'run' | 'reported' | 'suggestion';
/** For a run `id` is its `runKey`. */
export type ItemRef = { kind: CalendarKind; id: string };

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

/** An agent run on the calendar. Opened in its own panel, never edited like a task (BH-RUN-22). */
export const RUN_KIND = {
    label: 'Agent run',
    spokenName: (run: Run) => `Agent run, ${runWord(run)}, ${POWER_MARK[run.power].word}`,
    icon: (run: Run) => RUN_STATE[run.state].icon,
    /** An outline instead of a fill, dashed until the run has started. */
    look: (run: Run) =>
        run.state === 'planned' || run.state === 'offered'
            ? 'border border-dashed border-white/30 bg-white/[.02]'
            : 'border border-white/20 bg-white/[.04]',
};

/** A time the agent proposes. Not kept yet: a dotted accent outline, a sign and words say so (BH-MEM-16). */
export const SUGGESTION_KIND = {
    spokenName: 'Suggestion, not added yet',
    icon: 'sparkles',
    look: 'border-2 border-dotted border-accent-text bg-page',
} as const;

/** A schedule an app reported. Its name comes first so a narrow block still shows it; the words then say whose it is. */
export const REPORTED_KIND = {
    words: ({ app, name }: Reported) =>
        `${cleanName(name, 'A schedule without a name')}, reported by ${cleanName(app)}`,
    icon: 'plug' as const,
    look: 'border-[3px] border-double border-white/40 bg-transparent',
};
