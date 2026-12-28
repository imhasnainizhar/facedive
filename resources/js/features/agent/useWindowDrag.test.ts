import type { PointerEvent } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Edge, Place } from './geometry';
import { createSettle } from './settle';
import { windowDrag } from './useWindowDrag';

const PLACE: Place = { docked: false, box: { right: 24, bottom: 80, width: 380, height: 500 }, dockWidth: 400 };

let frames: FrameRequestCallback[] = [];
let page: EventTarget;

beforeEach(() => {
    frames = [];
    page = Object.assign(new EventTarget(), { matchMedia: () => ({ matches: false }) });
    vi.stubGlobal('window', page);
    vi.stubGlobal('requestAnimationFrame', (frame: FrameRequestCallback) => frames.push(frame));
    vi.stubGlobal('cancelAnimationFrame', () => {
        frames = [];
    });
});
afterEach(() => vi.unstubAllGlobals());

function settleDown() {
    for (let now = performance.now() + 16; frames.length > 0; now += 16) frames.shift()?.(now);
}

function open() {
    const panel = { offsetLeft: 596, offsetTop: 120, offsetWidth: 380, offsetHeight: 500, style: { translate: '' } };
    const ref = { current: panel as unknown as HTMLElement };
    const change = vi.fn();
    const commit = vi.fn();
    const drag = windowDrag(
        { current: null },
        {
            panel: ref,
            room: { width: 1000, height: 700, itemPanelWidth: 0 },
            place: PLACE,
            box: PLACE.box,
            dockWidth: PLACE.dockWidth,
            settle: createSettle(ref),
            change,
            commit,
        },
    );
    return { panel, drag, change, commit };
}

function pointer(x: number, y: number, t: number) {
    return {
        button: 0,
        pointerId: 1,
        clientX: x,
        clientY: y,
        timeStamp: t,
        target: { closest: () => null },
        currentTarget: { setPointerCapture: () => {} },
        preventDefault: () => {},
    } as unknown as PointerEvent<HTMLElement>;
}

function dragged(edge: Edge | 'move') {
    const opened = open();
    const handlers: Partial<Record<string, (event: PointerEvent<HTMLElement>) => void>> = opened.drag.handlers(edge);
    handlers.onPointerDown?.(pointer(700, 130, 0));
    handlers.onPointerMove?.(pointer(500, 90, 16));
    return { ...opened, handlers };
}

function escape() {
    const event = Object.assign(new Event('keydown', { cancelable: true }), { key: 'Escape' });
    const stopped = vi.spyOn(event, 'stopPropagation');
    page.dispatchEvent(event);
    return { taken: event.defaultPrevented && stopped.mock.calls.length > 0 };
}

describe('a pointer the system takes away', () => {
    it.each(['move', 'nw'] as const)('puts the window back and saves nothing (%s)', (edge) => {
        const { handlers, panel, change, commit } = dragged(edge);
        handlers.onPointerCancel?.(pointer(500, 90, 24));
        handlers.onLostPointerCapture?.(pointer(500, 90, 24));
        settleDown();
        expect(commit).not.toHaveBeenCalled();
        expect(panel.style.translate).toBe('');
        if (edge !== 'move') expect(change).toHaveBeenLastCalledWith(PLACE);
    });
});

describe('Escape while the window is held', () => {
    it.each(['move', 'nw'] as const)('cancels only the gesture, and leaves the next Escape alone (%s)', (edge) => {
        const { handlers, panel, change, commit } = dragged(edge);
        expect(escape().taken).toBe(true);
        handlers.onPointerUp?.(pointer(500, 90, 32));
        settleDown();
        expect(commit).not.toHaveBeenCalled();
        expect(panel.style.translate).toBe('');
        if (edge !== 'move') expect(change).toHaveBeenLastCalledWith(PLACE);
        expect(escape().taken).toBe(false);
    });

    it('is left alone once the window has been let go', () => {
        const { handlers } = dragged('move');
        handlers.onPointerUp?.(pointer(500, 90, 32));
        expect(escape().taken).toBe(false);
    });
});
