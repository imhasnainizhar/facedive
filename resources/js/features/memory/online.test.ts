import { describe, expect, it } from 'vitest';
import { BEAT_MS, createBeat } from './online';

function setup() {
    const clock = { now: 1_000_000_000, last: 0, visible: true, sent: 0 };
    const beat = createBeat({
        send: () => Promise.resolve((clock.sent += 1)),
        visible: () => clock.visible,
        last: { read: () => clock.last, write: (at) => (clock.last = at) },
        now: () => clock.now,
    });
    return { beat, clock };
}

describe('the note that the app is in use', () => {
    it('goes at most every 10 minutes, and not from a hidden page', async () => {
        const { beat, clock } = setup();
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
});
