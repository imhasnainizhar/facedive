import { describe, expect, it, vi } from 'vitest';
import { announcementOf } from './announcement';
import { entersMessage, stopIsLive } from './sendingRules';
import { change, turn } from './fixtures';
import { isOpening, wasClosed } from './opening';
import { settledFocus } from './status';

describe('Stop right after a send (D1)', () => {
    it('does nothing for the second click of a double click, and works from half a second on', () => {
        expect(stopIsLive(1000, 1150)).toBe(false);
        expect(stopIsLive(1000, 1499)).toBe(false);
        expect(stopIsLive(1000, 1500)).toBe(true);
    });

    it('works at once for an answer this tab did not start', () => {
        expect(stopIsLive(null, 1)).toBe(true);
    });
});

describe('Enter in the message box', () => {
    const key = { key: 'Enter', shiftKey: false, isComposing: false, keyCode: 13 };

    it('sends on a plain Enter only', () => {
        expect(entersMessage(key)).toBe(true);
        expect(entersMessage({ ...key, shiftKey: true })).toBe(false);
    });

    it('does not send the Enter that confirms an input method, which Safari reports as code 229', () => {
        expect(entersMessage({ ...key, keyCode: 229 })).toBe(false);
        expect(entersMessage({ ...key, isComposing: true })).toBe(false);
    });
});

describe('where the focus goes after the pressed button is gone', () => {
    const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

    it('moves to the card that replaced Undo and says what happened', async () => {
        const card = { focus: vi.fn() };
        const say = vi.fn();
        settledFocus(
            { isConnected: false },
            () => card,
            () => 'Removed again: Call Bob',
            say,
        );
        await settled();
        expect(card.focus).toHaveBeenCalledOnce();
        expect(say).toHaveBeenCalledWith('Removed again: Call Bob');
    });

    it('leaves the focus alone when the button is still there', async () => {
        const card = { focus: vi.fn() };
        const say = vi.fn();
        settledFocus(
            { isConnected: true },
            () => card,
            () => 'Removed again: Call Bob',
            say,
        );
        await settled();
        expect(card.focus).not.toHaveBeenCalled();
        expect(say).not.toHaveBeenCalled();
    });
});

describe('the panel drawn again by the next page', () => {
    it('takes the focus only when the person opens it', () => {
        wasClosed();
        expect(isOpening()).toBe(true);
        expect(isOpening()).toBe(false);
        wasClosed();
        expect(isOpening()).toBe(true);
    });
});

describe('what a screen reader hears when an answer ends', () => {
    it('counts the delete questions that wait for an answer', () => {
        const asked = turn({ id: 't', status: 'done' }, change({ id: 'c', state: 'asked', action: 'delete' }));
        expect(announcementOf(asked)).toBe('1 question about deleting.');
    });
});
