// What the consent page tells a person about an app (BH-CON-07). The app's words are shown as text and never trusted.

/** The one scope there is (docs/architecture/connector.md); any other is shown as asked, never left out. */
const PLANNER = 'planner';

export const MAY_PLANNER: readonly string[] = [
    'Read your tasks and events',
    'Add tasks and events, and change the ones it finds',
    'Ask to delete something. You answer inside Facedive; it cannot delete on its own',
];

export const MAY_NOT: readonly string[] = [
    'Delete anything without your yes',
    'Reach anything but your tasks and events',
];

export type Permission = { text: string; known: boolean };

/** One line per thing asked for, in the order asked. A scope Facedive does not know is shown as it came. */
export function permissionsOf(scopes: readonly string[]): Permission[] {
    const seen = new Set<string>();
    const lines: Permission[] = [];
    for (const scope of scopes) {
        if (seen.has(scope)) continue;
        seen.add(scope);
        if (scope === PLANNER) lines.push(...MAY_PLANNER.map((text) => ({ text, known: true })));
        else lines.push({ text: `Something Facedive does not know: ${cleanName(scope, scope)}`, known: false });
    }
    return lines;
}

/** Control and format characters: a line break, a zero-width space, or an override that reverses the text after it. */
const INVISIBLE = /[\p{Cc}\p{Cf}\u2028\u2029]/gu;

/** The name an app gave itself, made safe to show on one line; `fallback` when nothing readable is left. */
export function cleanName(name: string, fallback = 'An app without a name'): string {
    const cleaned = name.replace(INVISIBLE, ' ').replace(/\s+/g, ' ').trim();
    return cleaned === '' ? fallback : cleaned;
}
