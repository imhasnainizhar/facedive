// Words that came from outside, made safe to show.

/** Control and format characters: a line break, a zero-width space, or an override that reverses the text after it. */
const INVISIBLE = /[\p{Cc}\p{Cf}\u2028\u2029]/gu;

/** The name an app gave itself, made safe to show on one line; `fallback` when nothing readable is left. */
export function cleanName(name: string, fallback = 'An app without a name'): string {
    const cleaned = name.replace(INVISIBLE, ' ').replace(/\s+/g, ' ').trim();
    return cleaned === '' ? fallback : cleaned;
}
