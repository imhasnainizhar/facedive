// Only sizes and places are stored, never anything from a chat.

import { clamp } from '@/lib/math';

/** A floating window, measured from the right and bottom edges of its area, so it stays by them when those move. */
export type Box = { right: number; bottom: number; width: number; height: number };

export type Area = { width: number; height: number };

export type Edge = 'n' | 's' | 'e' | 'w' | 'ne' | 'nw' | 'se' | 'sw';

export type Place = {
    docked: boolean;
    /** Null until the person moves or resizes the window: it then stands by its button. */
    box: Box | null;
    dockWidth: number;
};

export const MARGIN = 8;
const MIN = { width: 320, height: 360 };
const MAX = { width: 720, height: 900 };
export const DEFAULT_PLACE: Place = { docked: false, box: null, dockWidth: 400 };

const side = (value: number, axis: 'width' | 'height', room: number) =>
    clamp(clamp(value, MIN[axis], MAX[axis]), 0, room);

export function clampBox(box: Box, area: Area): Box {
    const width = side(box.width, 'width', area.width - 2 * MARGIN);
    const height = side(box.height, 'height', area.height - 2 * MARGIN);
    return {
        width,
        height,
        right: clamp(box.right, MARGIN, area.width - MARGIN - width),
        bottom: clamp(box.bottom, MARGIN, area.height - MARGIN - height),
    };
}

export function moveBox(box: Box, dx: number, dy: number, area: Area): Box {
    return clampBox({ ...box, right: box.right - dx, bottom: box.bottom - dy }, area);
}

export function boxAt(left: number, top: number, width: number, height: number, area: Area): Box {
    return { right: area.width - left - width, bottom: area.height - top - height, width, height };
}

export function resizeBox(from: Box, edge: Edge, dx: number, dy: number, area: Area): Box {
    const box = clampBox(from, area);
    let { right, bottom, width, height } = box;
    if (edge.includes('w')) width = side(box.width - dx, 'width', area.width - MARGIN - box.right);
    if (edge.includes('e')) {
        const left = box.right + box.width;
        width = side(box.width + dx, 'width', left - MARGIN);
        right = left - width;
    }
    if (edge.includes('n')) height = side(box.height - dy, 'height', area.height - MARGIN - box.bottom);
    if (edge.includes('s')) {
        const top = box.bottom + box.height;
        height = side(box.height + dy, 'height', top - MARGIN);
        bottom = top - height;
    }
    return { right, bottom, width, height };
}

export function clampDockWidth(width: number, area: Area): number {
    return side(width, 'width', area.width - MARGIN);
}

export type Rect = { left: number; top: number; width: number; height: number };

export function morphOnto(panel: Rect, button: Rect): { sx: number; sy: number; ox: number; oy: number } {
    const sx = panel.width > 0 ? Math.min(button.width / panel.width, 0.95) : 0.1;
    const sy = panel.height > 0 ? Math.min(button.height / panel.height, 0.95) : 0.1;
    return { sx, sy, ox: (button.left - panel.left) / (1 - sx), oy: (button.top - panel.top) / (1 - sy) };
}

function record(value: unknown): Record<string, unknown> {
    return typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {};
}

const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);

export function parsePlace(text: string | null): Place {
    let read: unknown = null;
    try {
        read = JSON.parse(text ?? 'null');
    } catch {
        // Not ours, or cut short.
    }
    const { docked, box, dockWidth } = record(read);
    const { right, bottom, width, height } = record(box);
    return {
        docked: docked === true,
        box:
            finite(right) && finite(bottom) && finite(width) && finite(height)
                ? { right, bottom, width, height }
                : null,
        dockWidth: finite(dockWidth) ? dockWidth : DEFAULT_PLACE.dockWidth,
    };
}

const KEY = 'facedive.agent.window';

type Storage = () => Pick<globalThis.Storage, 'getItem' | 'setItem'>;

/** Reading `localStorage` itself throws when the browser blocks it. */
export function loadPlace(storage: Storage = () => window.localStorage): Place {
    try {
        return parsePlace(storage().getItem(KEY));
    } catch {
        return DEFAULT_PLACE;
    }
}

export function savePlace(place: Place, storage: Storage = () => window.localStorage): void {
    try {
        storage().setItem(KEY, JSON.stringify(place));
    } catch {
        // Blocked or full: the window is simply not remembered.
    }
}
