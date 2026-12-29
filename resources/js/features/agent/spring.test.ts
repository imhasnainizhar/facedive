import { describe, expect, it } from 'vitest';
import { releaseSpeed, resting, step, throwBox } from './spring';

const AREA = { width: 1000, height: 700 };
const BOX = { right: 24, bottom: 80, width: 380, height: 500 };

describe('the window settling after it is let go', () => {
    it('comes to rest, passing its target only a little even when thrown hard at it', () => {
        let spring = { offset: 0, speed: 1200 };
        let furthest = 0;
        for (let frame = 0; frame < 60; frame += 1) {
            spring = step(spring, 1 / 60);
            furthest = Math.max(furthest, Math.abs(spring.offset));
        }
        expect(resting(spring)).toBe(true);
        expect(furthest).toBeLessThan(25);
    });

    it('ends inside the area after a throw at an edge or a pull past it', () => {
        const flung = releaseSpeed(
            [
                { t: 0, x: 0, y: 0 },
                { t: 16, x: 400, y: 400 },
            ],
            16,
        );
        expect(throwBox(BOX, flung, AREA).box).toEqual({ ...BOX, right: 8, bottom: 8 });
        const pulled = throwBox({ ...BOX, right: -20 }, flung, AREA);
        expect(pulled.box.right).toBe(8);
        expect(pulled.speed.x).toBe(0);
    });
});
