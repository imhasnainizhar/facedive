import { describe, expect, it } from 'vitest';
import { accentPicker, endAccentPickers } from './appearance';
import type { Accent } from '@/types';

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

function slowServer() {
    const sent: Accent[] = [];
    const replies: ((kept: boolean) => void)[] = [];
    const save = (accent: Accent) => {
        sent.push(accent);
        return new Promise<boolean>((resolve) => replies.push(resolve));
    };
    return { save, sent, replies };
}

describe('accent picks of a person who is gone', () => {
    it('leaves the queued pick unsent and the page alone for the next person', async () => {
        const server = slowServer();
        const shown: Accent[] = [];
        const picker = accentPicker({ initial: 'blue', apply: (accent) => shown.push(accent), save: server.save });

        const red = picker.pick('red');
        await settled();
        const green = picker.pick('green');
        await settled();
        expect(server.sent).toEqual(['red']);
        const before = shown.length;

        endAccentPickers();
        server.replies[0]?.(true);

        expect(await red).toBe('superseded');
        expect(await green).toBe('superseded');
        expect(server.sent).toEqual(['red']);
        expect(shown.length).toBe(before);
    });
});

describe('closing Settings before the last pick is answered', () => {
    it('puts the last pick on the page when it is saved, whatever a reload showed in between', async () => {
        const server = slowServer();
        let page: Accent = 'blue';
        const picker = accentPicker({ initial: 'blue', apply: (accent) => (page = accent), save: server.save });

        void picker.pick('red');
        await settled();
        const green = picker.pick('green');
        server.replies[0]?.(true);
        await settled();

        // Closing Settings reloaded the page; its reply carried the accent the server had before Green.
        page = 'red';
        server.replies[1]?.(true);

        expect(await green).toBe('saved');
        expect(page).toBe('green');
    });
});
