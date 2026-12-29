import { useEffect, useRef } from 'react';
import { useCinema } from '../media';
import { topAt, useRestWhenStill } from '../motion';
import { useScrollProgress } from '../scene';
import { findParts, paintScene, type SceneParts } from './depth';
import { Scene } from './Scene';
import { SCENES } from './scenes';
import './people.css';

export function PeopleAtWork() {
    const section = useRef<HTMLElement>(null);
    const parts = useRef<SceneParts[] | null>(null);
    const pinned = useCinema();
    useRestWhenStill(pinned, section);

    // The small ambient movements run only while the pinned section is on screen.
    useEffect(() => {
        const root = section.current;
        if (!pinned || !root) return;
        const observer = new IntersectionObserver(([entry]) =>
            root.toggleAttribute('data-live', entry?.isIntersecting === true),
        );
        observer.observe(root);
        return () => {
            observer.disconnect();
            root.removeAttribute('data-live');
            parts.current = null;
            for (const scene of root.querySelectorAll<HTMLElement>('[data-scene]')) scene.style.pointerEvents = '';
        };
    }, [pinned]);

    useScrollProgress(section, (p) => {
        const root = section.current;
        if (!pinned || !root) return;
        parts.current ??= [...root.querySelectorAll<HTMLElement>('[data-scene]')].map(findParts);
        // Not clamped: below 0 the section is still on its way in, and the first scene is already at work.
        const t = -topAt(p, root) / Math.max(1, root.offsetHeight - window.innerHeight);
        parts.current.forEach((scene, i) => paintScene(scene, t, SCENES.length, i));
    });

    return (
        <section
            ref={section}
            aria-labelledby="people-title"
            data-pinned={pinned || undefined}
            className={`paw relative ${pinned ? 'h-[430vh]' : ''}`}
        >
            <h2 id="people-title" className="sr-only">
                People at work with their calendar
            </h2>
            <div className={pinned ? 'sticky top-0 h-screen overflow-hidden' : ''}>
                <ol className={pinned ? 'paw-deck relative h-full' : 'flex flex-col gap-24 py-24'}>
                    {SCENES.map((scene, i) => (
                        <Scene key={scene.title} scene={scene} pinned={pinned} first={i === 0} />
                    ))}
                </ol>
            </div>
        </section>
    );
}
