import { loadHeroWorld } from './heroWorld';
import { SceneLayer, type SceneProps } from './SceneLayer';

/** Still slabs as [left %, top %, width %, height %, tilt deg], all clear of the centre. */
const SLABS = [
    [4, 12, 13, 14, -9],
    [15, 62, 10, 18, 7],
    [2, 78, 16, 11, -4],
    [23, 5, 9, 9, 6],
    [80, 8, 14, 12, 8],
    [72, 70, 12, 20, -7],
    [89, 45, 13, 13, -5],
    [63, 86, 11, 10, 4],
] as const;

const still = (
    <div
        className="absolute inset-0"
        style={{
            background:
                'radial-gradient(60% 55% at 12% 8%, rgba(150,170,220,.10), transparent 70%), radial-gradient(50% 45% at 92% 90%, rgba(220,160,130,.07), transparent 70%), #0F0F0F',
        }}
    >
        {SLABS.map(([left, top, width, height, tilt]) => (
            <div
                key={`${left}-${top}`}
                className="absolute rounded-2xl"
                style={{
                    left: `${left}%`,
                    top: `${top}%`,
                    width: `${width}%`,
                    height: `${height}%`,
                    transform: `rotate(${tilt}deg)`,
                    background: 'linear-gradient(160deg, rgba(190,200,230,.07), rgba(255,255,255,.015))',
                    boxShadow: 'inset 0 1px 0 rgba(255,255,255,.10), 0 0 0 1px rgba(255,255,255,.05)',
                }}
            />
        ))}
    </div>
);

export function HeroScene(props: SceneProps) {
    return <SceneLayer {...props} still={still} load={loadHeroWorld} />;
}
