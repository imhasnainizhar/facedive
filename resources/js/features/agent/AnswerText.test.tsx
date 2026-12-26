import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { AnswerText } from './AnswerText';

const html = (text: string) => renderToStaticMarkup(<AnswerText text={text} />);

describe('the answer text', () => {
    it('keeps a script, a javascript: link and an image from doing anything', () => {
        const out = html(
            '<script>alert(1)</script> <img src=x onerror=alert(1)>\n\n[click](javascript:alert(1)) ![spy](https://evil.test/p.png?q=secret) [data](data:text/html,hi)',
        );
        expect(out).not.toContain('<script');
        expect(out).not.toContain('<img');
        expect(out).toContain('&lt;script&gt;');
        expect(out).not.toContain('javascript:');
        expect(out).not.toContain('data:text');
        expect(out).not.toContain('evil.test');
        expect(out).toContain('click');
        expect(out).toContain('spy');
    });

    it('opens a web link in a new tab and shows where it goes', () => {
        const out = html('See [the docs](https://example.com/a?b=1) and https://example.org/x.');
        expect(out).toContain('href="https://example.com/a?b=1"');
        expect(out).toContain('target="_blank"');
        expect(out).toContain('rel="noopener noreferrer"');
        expect(out).toContain('(https://example.com/a?b=1)');
        expect(out).toContain('href="https://example.org/x"');
    });

    it('renders paragraphs, line breaks, bold, lists and inline code', () => {
        const out = html('One **bold** and `code`\nnext line\n\n- a\n- b\n\n1. first\n2. second');
        expect(out).toContain('<strong>bold</strong>');
        expect(out).toContain('code</code>');
        expect(out).toContain('<br/>');
        expect(out).toContain('<ul');
        expect(out).toContain('<ol');
        expect(out.match(/<li>/g)).toHaveLength(4);
    });

    it('keeps the numbers of an ordered list that blank lines cut apart', () => {
        const out = html('1. first\n\n2. second\n\n3. third');
        expect(out).toContain('<ol start="2"');
        expect(out).toContain('<ol start="3"');
    });
});
