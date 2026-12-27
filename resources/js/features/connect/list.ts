// The lists of Settings > Connected apps as they change under the person's hands: an answer moves a question into the
// changes, and "more" adds a page that may overlap what is already there.

import type { AppChange, Change } from '@/types';

/** Newest first; the id settles changes made at the same moment, as the server does. */
export function newestFirst(a: AppChange, b: AppChange): number {
    const byTime = Date.parse(b.at) - Date.parse(a.at);
    return byTime !== 0 ? byTime : b.id < a.id ? -1 : b.id > a.id ? 1 : 0;
}

/** `page` after `listed`: a change the person already has is not shown twice, and none of the page is lost. */
export function appendPage(listed: readonly AppChange[], page: readonly AppChange[]): AppChange[] {
    const known = new Set(listed.map(({ id }) => id));
    return [...listed, ...page.filter(({ id }) => !known.has(id))];
}

export type Lists = { asked: AppChange[]; changes: AppChange[] };

/**
 * The server's answer about one change. It replaces the change wherever it is; once a question has an answer it leaves
 * the questions and takes its place among the changes.
 */
export function settle({ asked, changes }: Lists, reply: Change): Lists {
    const was = [...asked, ...changes].find(({ id }) => id === reply.id);
    if (was === undefined) return { asked, changes };
    const now: AppChange = { ...was, ...reply };
    if (now.state === 'asked') return { asked: asked.map((change) => (change.id === now.id ? now : change)), changes };
    return {
        asked: asked.filter(({ id }) => id !== now.id),
        changes: [...changes.filter(({ id }) => id !== now.id), now].sort(newestFirst),
    };
}
