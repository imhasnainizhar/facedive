import { useReducedMotion } from '@/lib/motion';
import { useMediaQuery } from './useMediaQuery';

let webgl: boolean | undefined;

/** three needs WebGL 2. The probe's context is released at once: browsers cap how many can be alive. */
function hasWebgl(): boolean {
    if (webgl === undefined) {
        const context = document.createElement('canvas').getContext('webgl2', { failIfMajorPerformanceCaveat: true });
        webgl = context !== null;
        context?.getExtension('WEBGL_lose_context')?.loseContext();
    }

    return webgl;
}

export function useCanRender3d(): boolean {
    const wide = useMediaQuery('(min-width: 768px)');
    const reduced = useReducedMotion();

    return wide && !reduced && hasWebgl();
}
