import { describe, expect, it } from 'vitest';
import { accentPicker } from './appearance';
import type { Accent } from '@/types';

/** A save the test finishes by hand, so replies can come in any order. */
function slowServer() {
    const sent: Accent[] = [];
    const replies: ((kept: boolean) => void)[] = [];
    let open = 0;
    let mostAtOnce = 0;
    const save = (accent: Accent) => {
        sent.push(accent);
        mostAtOnce = Math.max(mostAtOnce, ++open);
        return new Promise<boolean>((resolve) => {
            replies.push((kept) => {
                open--;
                resolve(kept);
            });
        });
    };
    return { save, sent, replies, mostAtOnce: () => mostAtOnce };
}

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('picking accents faster than the server answers', () => {
    it('ends on the later pick when the earlier save fails, and sends one save at a time', async () => {
        const server = slowServer();
        const shown: Accent[] = [];
        const picker = accentPicker({ initial: 'blue', apply: (accent) => shown.push(accent), save: server.save });

        const red = picker.pick('red');
        await settled();
        const green = picker.pick('green');
        await settled();
        expect(server.sent).toEqual(['red']);

        server.replies[0]?.(false);
        await settled();
        server.replies[1]?.(true);

        expect(await red).toBe('superseded');
        expect(await green).toBe('saved');
        expect(server.sent).toEqual(['red', 'green']);
        expect(server.mostAtOnce()).toBe(1);
        expect(shown.at(-1)).toBe('green');
        expect(picker.confirmed).toBe('green');
    });

    it('never sends a pick that a later one has replaced before its turn', async () => {
        const server = slowServer();
        const picker = accentPicker({ initial: 'blue', apply: () => {}, save: server.save });

        void picker.pick('red');
        await settled();
        void picker.pick('orange');
        const green = picker.pick('green');
        await settled();
        server.replies[0]?.(true);
        await settled();
        server.replies[1]?.(true);

        expect(await green).toBe('saved');
        expect(server.sent).toEqual(['red', 'green']);
    });

    it('goes back to the accent the server kept when the last save fails', async () => {
        const server = slowServer();
        const shown: Accent[] = [];
        const picker = accentPicker({ initial: 'blue', apply: (accent) => shown.push(accent), save: server.save });

        void picker.pick('red');
        await settled();
        const green = picker.pick('green');
        await settled();
        server.replies[0]?.(true);
        await settled();
        server.replies[1]?.(false);

        expect(await green).toBe('reverted');
        expect(shown.at(-1)).toBe('red');
        expect(picker.confirmed).toBe('red');
    });
});
