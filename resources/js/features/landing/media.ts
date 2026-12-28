import { useSyncExternalStore } from 'react';
import { useMediaQuery } from './scene/useMediaQuery';

/** A phone-width screen, where the landing pictures show one day, as the app does. */
export const useNarrow = () => useMediaQuery('(max-width: 559px)');

const CINEMA = '(min-height: 640px) and (prefers-reduced-motion: no-preference)';

/** From this width a week and what stands beside it fit side by side. AppWindow's `min-[960px]` classes match it. */
export const BESIDE = 960;

export const useCinema = (minWidth = 768) => useMediaQuery(`(min-width: ${minWidth}px) and ${CINEMA}`);

/** The window's size without its scrollbar, for a scene that has to fill it. */
export function useViewport(): { width: number; height: number } {
    const size = useSyncExternalStore(
        (onChange) => {
            window.addEventListener('resize', onChange);
            return () => window.removeEventListener('resize', onChange);
        },
        () => `${document.documentElement.clientWidth}x${window.innerHeight}`,
        () => '1280x800',
    );
    const [width = 1280, height = 800] = size.split('x').map(Number);
    return { width, height };
}
