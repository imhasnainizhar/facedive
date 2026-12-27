// What the consent page tells a person about an app (BH-CON-07). The app's words are shown as text and never trusted.

import { cleanName } from '@/lib/text';

export { cleanName };

/** The one scope there is (docs/architecture/connector.md); any other is shown as asked, never left out. */
const PLANNER = 'planner';

export const MAY_PLANNER: readonly string[] = [
    'Read your tasks and events',
    'Add tasks and events, and change the ones it finds',
    'Ask to delete something. You answer inside Facedive; it cannot delete on its own',
    'Take the runs you planned for your own app, read their instructions and send back results',
];

export const MAY_NOT: readonly string[] = [
    'Delete anything without your yes',
    'Reach anything but your tasks, your events and the runs you planned for your own app',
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
