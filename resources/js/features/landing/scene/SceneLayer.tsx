import { useEffect, useRef, type ReactNode, type RefObject } from 'react';
import { follow } from './scrollMath';
import { useCanRender3d } from './useCanRender3d';

export type SceneProps = {
    className?: string;
    progress: RefObject<number>;
};

type Frame = {
    progress: number;
    /** Seconds the scene has actually been drawing. */
    time: number;
    /** Pointer across the window, -1 to 1, eased; y points up. */
    pointerX: number;
    pointerY: number;
};

type World = {
    resize: (width: number, height: number) => void;
    render: (frame: Frame) => void;
    dispose: () => void;
};

/** The scenes are soft, so past this many pixels they are drawn smaller and stretched. */
const MAX_PIXELS = 2_500_000;
/** A scene is built this far ahead of the viewport, so it is ready when it is seen. */
const BUILD_AHEAD = '100% 0px';
const POINTER_EASE = { ease: 1 / 3, arrive: 0 };

export const pixelRatio = (width: number, height: number): number =>
    Math.min(window.devicePixelRatio, 1.5, Math.sqrt(MAX_PIXELS / (width * height)));

export type LoadWorld = () => Promise<(canvas: HTMLCanvasElement) => World>;

/** Draws a world over a CSS still, which shows whenever the world cannot. */
export function SceneLayer({ className, progress, still, load }: SceneProps & { still: ReactNode; load: LoadWorld }) {
    const host = useRef<HTMLDivElement>(null);
    const enabled = useCanRender3d();

    useEffect(() => {
        const element = host.current;

        if (!enabled || !element) {
            return;
        }

        return run(element, progress, load);
    }, [enabled, progress, load]);

    return (
        <div aria-hidden="true" className={`pointer-events-none absolute inset-0 overflow-hidden ${className ?? ''}`}>
            {still}
            <div ref={host} className="absolute inset-0" />
        </div>
    );
}

function run(host: HTMLDivElement, progress: RefObject<number>, load: LoadWorld): () => void {
    // A canvas per run: a context that was given up cannot be asked for again, and strict mode mounts twice.
    const canvas = document.createElement('canvas');
    canvas.style.cssText = 'display:block;width:100%;height:100%;opacity:0;transition:opacity .9s ease';

    let world: World | null = null;
    let over = false;
    let onScreen = false;
    let frame = 0;
    let last = 0;
    let time = 0;
    let targetX = 0;
    let targetY = 0;
    let pointerX = 0;
    let pointerY = 0;
    const listening = new AbortController();
    const { signal } = listening;

    const stop = () => {
        over = true;
        near.disconnect();
        seen.disconnect();
        sized.disconnect();
        // Before dispose(): giving the context up fires webglcontextlost.
        listening.abort();
        cancelAnimationFrame(frame);
        frame = 0;
        canvas.remove();
        world?.dispose();
        world = null;
    };

    const draw = (now: number) => {
        frame = 0;

        if (!world || !onScreen || document.hidden) {
            return;
        }

        const delta = last ? Math.min(0.05, (now - last) / 1000) : 0;
        last = now;
        time += delta;
        pointerX = follow(pointerX, targetX, delta, POINTER_EASE);
        pointerY = follow(pointerY, targetY, delta, POINTER_EASE);

        try {
            world.render({ progress: progress.current, time, pointerX, pointerY });
        } catch {
            stop();
            return;
        }

        canvas.style.opacity = '1';
        frame = requestAnimationFrame(draw);
    };

    const wake = () => {
        if (world && onScreen && !document.hidden && !frame) {
            last = 0;
            frame = requestAnimationFrame(draw);
        }
    };

    const fit = () => {
        if (world && host.clientWidth > 0 && host.clientHeight > 0) {
            world.resize(host.clientWidth, host.clientHeight);
            // Resizing clears the canvas; the loop may be idle, so ask for a frame.
            wake();
        }
    };

    const onPointer = (event: PointerEvent) => {
        targetX = (event.clientX / window.innerWidth) * 2 - 1;
        targetY = 1 - (event.clientY / window.innerHeight) * 2;
    };

    const seen = new IntersectionObserver(([entry]) => {
        onScreen = entry?.isIntersecting ?? false;
        wake();
    });
    const sized = new ResizeObserver(fit);
    const near = new IntersectionObserver(
        ([entry]) => {
            if (!entry?.isIntersecting) {
                return;
            }

            near.disconnect();
            load()
                .then((create) => {
                    if (over) {
                        return;
                    }

                    host.append(canvas);
                    world = create(canvas);
                    fit();
                })
                // No chunk or no context: the still stays.
                .catch(stop);
        },
        { rootMargin: BUILD_AHEAD },
    );

    near.observe(host);
    seen.observe(host);
    sized.observe(host);
    document.addEventListener('visibilitychange', wake, { signal });
    window.addEventListener('pointermove', onPointer, { passive: true, signal });
    canvas.addEventListener('webglcontextlost', stop, { signal });

    return stop;
}
