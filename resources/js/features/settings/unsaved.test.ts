import { describe, expect, it } from 'vitest';
import { createLeaveGuard } from './unsaved';

function setUp(onShow?: (section: string | undefined) => void) {
    const seen = { asking: false, left: 0, discarded: 0 };
    const guard = createLeaveGuard((asking) => (seen.asking = asking), onShow);
    const leave = () => guard.leave(() => seen.left++);
    const edit = () => guard.hold(() => seen.discarded++);
    return { guard, seen, leave, edit };
}

describe('leaving Settings with an unsaved edit', () => {
    it('asks first and stays until the person answers', () => {
        const { seen, leave, edit } = setUp();
        edit();

        leave();

        expect(seen).toEqual({ asking: true, left: 0, discarded: 0 });
    });

    it('keeps the edit and stays on Keep editing', () => {
        const { guard, seen, leave, edit } = setUp();
        edit();
        leave();

        guard.keep();

        expect(seen).toEqual({ asking: false, left: 0, discarded: 0 });
        leave();
        expect(seen.asking).toBe(true);
    });

    it('drops the edit and then leaves on Discard', () => {
        const { guard, seen, leave, edit } = setUp();
        edit();
        leave();

        guard.discard();

        expect(seen).toEqual({ asking: false, left: 1, discarded: 1 });
    });

    it('asks nothing once the edit is saved or typed back', () => {
        const { seen, leave, edit } = setUp();
        const release = edit();
        release();

        leave();

        expect(seen).toEqual({ asking: false, left: 1, discarded: 0 });
    });
});

describe('closing Settings while a save is in flight', () => {
    it('waits for the answer and closes once it is a success', () => {
        const { guard, seen, leave } = setUp();
        const answered = guard.sending();

        leave();

        expect(seen).toEqual({ asking: false, left: 0, discarded: 0 });
        answered(true);
        expect(seen).toEqual({ asking: false, left: 1, discarded: 0 });
    });

    it('stays open when the answer is a failure', () => {
        const { guard, seen, leave } = setUp();
        const answered = guard.sending();
        leave();

        answered(false);

        expect(seen.left).toBe(0);
        leave();
        expect(seen.left).toBe(1);
    });
});

describe('an edit in a section that stays mounted', () => {
    it('is asked about on closing and not on going to another section', () => {
        const shown: (string | undefined)[] = [];
        const { guard, seen, leave } = setUp((section) => shown.push(section));
        guard.hold(() => seen.discarded++, 'account');

        guard.change(() => seen.left++);
        expect(seen).toEqual({ asking: false, left: 1, discarded: 0 });

        leave();
        expect(seen.asking).toBe(true);
        guard.keep();
        expect(shown).toEqual(['account']);
    });
});
