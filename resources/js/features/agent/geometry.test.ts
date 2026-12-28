import { describe, expect, it } from 'vitest';
import { clampBox, DEFAULT_PLACE, loadPlace, morphOnto, moveBox, parsePlace, resizeBox, savePlace } from './geometry';

const AREA = { width: 1000, height: 700 };
const BOX = { right: 24, bottom: 80, width: 380, height: 500 };

describe('the agent window stays inside its area', () => {
    it('stops at the edges when dragged past them', () => {
        expect(moveBox(BOX, -5000, -5000, AREA)).toEqual({ ...BOX, right: 612, bottom: 192 });
        expect(moveBox(BOX, 5000, 5000, AREA)).toEqual({ ...BOX, right: 8, bottom: 8 });
    });

    it('comes back in, and shrinks, after the browser window got smaller', () => {
        const stored = { right: 600, bottom: 300, width: 600, height: 650 };
        expect(clampBox(stored, { width: 500, height: 400 })).toEqual({
            right: 8,
            bottom: 8,
            width: 484,
            height: 384,
        });
    });

    it('keeps the opposite edge still while an edge is dragged past the minimum or the area', () => {
        const narrow = resizeBox(BOX, 'w', 5000, 0, AREA);
        expect(narrow).toEqual({ ...BOX, width: 320 });
        const wide = resizeBox(BOX, 'e', 5000, 0, AREA);
        expect(wide).toEqual({ ...BOX, right: 8, width: 396 });
        expect(wide.right + wide.width).toBe(BOX.right + BOX.width);
        const short = resizeBox(BOX, 's', 0, -5000, AREA);
        expect(short).toEqual({ ...BOX, bottom: 220, height: 360 });
    });
});

describe('the window morphs onto its button', () => {
    it('lands exactly on it at the closed scale', () => {
        const panel = { left: 500, top: 100, width: 380, height: 600 };
        const button = { left: 850, top: 720, width: 44, height: 44 };
        const { sx, sy, ox, oy } = morphOnto(panel, button);
        expect(panel.left + ox * (1 - sx)).toBeCloseTo(button.left);
        expect(panel.top + oy * (1 - sy)).toBeCloseTo(button.top);
        expect(panel.width * sx).toBeCloseTo(button.width);
        expect(panel.height * sy).toBeCloseTo(button.height);
    });
});

describe('the remembered place', () => {
    it.each([null, '', 'not json', '42', 'null', '[]', '{"box":{"right":"1"},"dockWidth":null,"docked":"yes"}'])(
        'falls back to the default for %s',
        (stored) => {
            expect(parsePlace(stored)).toEqual(DEFAULT_PLACE);
        },
    );

    it('drops a box with a number missing or not finite', () => {
        expect(parsePlace('{"docked":true,"box":{"right":1,"bottom":2,"width":1e999,"height":4}}')).toEqual({
            ...DEFAULT_PLACE,
            docked: true,
        });
    });

    it('works without storage when the browser blocks it', () => {
        const blocked = () => {
            throw new Error('SecurityError');
        };
        expect(loadPlace(blocked)).toEqual(DEFAULT_PLACE);
        expect(() => savePlace(DEFAULT_PLACE, blocked)).not.toThrow();
    });
});
