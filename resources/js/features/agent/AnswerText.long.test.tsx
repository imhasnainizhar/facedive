import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { AnswerText } from './AnswerText';

// A result may be 200,000 characters of anything; opening the run must not freeze the tab (m3-review 15).
describe('the answer text on a very long line', () => {
    it.each([
        ['unclosed brackets', '['.repeat(200_000)],
        ['unclosed image brackets', '!['.repeat(100_000)],
        ['links that never close', '[a]('.repeat(50_000)],
    ])('is read in well under two seconds for %s', (_name, text) => {
        const started = performance.now();
        renderToStaticMarkup(<AnswerText text={text} />);
        expect(performance.now() - started).toBeLessThan(2000);
    });

    it('still turns an ordinary link into a link', () => {
        const out = renderToStaticMarkup(<AnswerText text="See [the docs](https://example.com/a) now." />);
        expect(out).toContain('href="https://example.com/a"');
    });
});
