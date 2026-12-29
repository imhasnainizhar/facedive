import type { SceneSpec } from './scenes';

type Props = { scene: SceneSpec; pinned: boolean; first: boolean };

export function Scene({ scene: { title, line, back, desk, person, bits }, pinned, first }: Props) {
    return (
        <li
            data-scene
            data-motion
            className={`flex flex-col items-center px-4 md:px-8 ${pinned ? `absolute inset-0 justify-center pt-16 ${first ? '' : 'pointer-events-none opacity-0'}` : ''}`}
        >
            <div className="max-w-[640px] text-center">
                <h3 className="l-h3 text-balance">{title}</h3>
                <p className="mt-3 text-balance text-body text-secondary">{line}</p>
            </div>
            <div className="paw-frame mt-6">
                <div data-board data-motion className="paw-board">
                    <div aria-hidden="true" className="paw-art l-raised">
                        <Layer depth={-14}>{back}</Layer>
                        <Layer depth={22}>{desk}</Layer>
                        <Layer depth={52}>{person}</Layer>
                    </div>
                    <div className="paw-bits">{bits}</div>
                </div>
            </div>
        </li>
    );
}

/** `depth` is how far the layer travels sideways as the eye comes round to face the scene. */
function Layer({ depth, children }: { depth: number; children: React.ReactNode }) {
    return (
        <svg
            data-depth={depth}
            data-motion
            viewBox="-17.6 0 835.2 540"
            preserveAspectRatio="xMidYMax slice"
            className="paw-layer"
            focusable="false"
        >
            {children}
        </svg>
    );
}
