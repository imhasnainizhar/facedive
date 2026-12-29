import { describe, expect, it } from 'vitest';
import { shownAt } from './depth';

const COUNT = 4;

describe('the people scenes', () => {
    it('never has two scenes readable at one scroll position', () => {
        const doubled: string[] = [];

        for (let step = -200; step <= 4200; step++) {
            const t = step / 4000;
            const seen = Array.from({ length: COUNT }, (_, i) => shownAt(t, COUNT, i)).filter((o) => o > 0.05);

            if (seen.length > 1) doubled.push(`${t}: ${seen.map((o) => o.toFixed(2)).join(' + ')}`);
        }

        expect(doubled).toEqual([]);
    });
});
