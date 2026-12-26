import { isComposing } from '../calendar/ItemPanel';

/** For this long after a send, Stop is on screen but does nothing: it sits where Send was, under a double click. */
export const STOP_GRACE_MS = 500;

export function stopIsLive(sentAt: number | null, now: number): boolean {
    return sentAt === null || now - sentAt >= STOP_GRACE_MS;
}

/** Enter sends; Shift+Enter is a new line, and an input method's Enter is its own. */
export function entersMessage(event: Pick<KeyboardEvent, 'key' | 'shiftKey' | 'isComposing' | 'keyCode'>): boolean {
    return event.key === 'Enter' && !event.shiftKey && !isComposing(event);
}
