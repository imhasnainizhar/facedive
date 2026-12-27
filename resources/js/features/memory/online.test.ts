import { describe, expect, it } from 'vitest';
import { BEAT_MS, createBeat } from './online';

function setup(learns: boolean) {
    const clock = { now: 1_000_000_000, last: 0, visible: true, sent: 0 };
    const beat = createBeat({
        readLearns: () => Promise.resolve(learns),
        send: () => Promise.resolve((clock.sent += 1)),
        visible: () => clock.visible,
        last: { read: () => clock.last, write: (at) => (clock.last = at) },
        now: () => clock.now,
    });
    return { beat, clock };
}

describe('the note that the app is in use', () => {
    it('goes at most every 10 minutes, and not from a hidden page', async () => {
        const { beat, clock } = setup(true);
        await beat.used();
        clock.now += BEAT_MS - 1;
        await beat.used();
        expect(clock.sent).toBe(1);

        clock.now += 1;
        clock.visible = false;
        await beat.used();
        expect(clock.sent).toBe(1);

        clock.visible = true;
        await beat.used();
        expect(clock.sent).toBe(2);
    });

    it('never goes with learning off, also when it is switched off here', async () => {
        const off = setup(false);
        await off.beat.used();
        expect(off.clock.sent).toBe(0);

        const on = setup(true);
        await on.beat.used();
        on.beat.setLearns(false);
        on.clock.now += BEAT_MS;
        await on.beat.used();
        expect(on.clock.sent).toBe(1);
    });
});
