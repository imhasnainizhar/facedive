// The arithmetic of the scroll scenes. Scenes write transform and opacity straight to the DOM, never through state.
import { useEffect } from 'react';
import type { RefObject } from 'react';
import { clamp } from '@/lib/math';

export const mix = (from: number, to: number, t: number) => from + (to - from) * t;

/** An element's distance from the top of the window, read back from useScrollProgress's number. */
export const topAt = (p: number, element: HTMLElement) =>
    window.innerHeight - p * (element.offsetHeight + window.innerHeight);

export const pinnedAt = (p: number, section: HTMLElement) =>
    clamp(-topAt(p, section) / Math.max(1, section.offsetHeight - window.innerHeight), 0, 1);

type Fit = { reserve: number; hours: number; min: number; max: number };

/** The hour height that lets `hours` of a week fit the window beside the `reserve` pixels of everything else. */
export const fitHourHeight = (height: number, { reserve, hours, min, max }: Fit) =>
    Math.round(clamp((height - reserve) / hours, min, max));

export function paint(element: HTMLElement | null | undefined, transform: string, opacity?: number): void {
    if (!element) return;
    element.style.transform = transform;
    if (opacity !== undefined) element.style.opacity = String(opacity);
}

export function useRestWhenStill(cinema: boolean, root: RefObject<HTMLElement | null>): void {
    useEffect(() => {
        if (cinema) return;
        for (const element of root.current?.querySelectorAll<HTMLElement>('[data-motion]') ?? []) {
            element.style.transform = '';
            element.style.opacity = '';
        }
    }, [cinema, root]);
}
