import { asked, undoable } from './TurnView';
import { billingWall } from '@/features/billing/access';
import type { Turn } from '@/types';

const plural = (count: number, one: string, many: string) => `${count} ${count === 1 ? one : many}`;

/** What a screen reader hears when an answer is finished: its words, its changes and the questions that wait. */
export function announcementOf(turn: Turn): string {
    const words = turn.parts
        .flatMap((part) => (part.kind === 'text' ? [part.text] : []))
        .join(' ')
        .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
        .replace(/[*`]/g, '');
    const made = undoable(turn).length;
    const waiting = asked(turn).length;
    const spoken = [
        words,
        made > 0 ? `${plural(made, 'change', 'changes')} made.` : '',
        waiting > 0 ? `${plural(waiting, 'question', 'questions')} about deleting.` : '',
        billingWall(turn.notice?.code, 'turn')?.sentence ?? turn.notice?.message ?? '',
    ]
        .filter((each) => each !== '')
        .join(' ');
    return spoken === '' ? 'The agent finished.' : spoken;
}
