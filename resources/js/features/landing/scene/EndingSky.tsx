import { SceneLayer, type SceneProps } from './SceneLayer';
import { loadSkyWorld } from './skyWorld';

const STARS = [
    ['1px 1px at 23px 41px', '.7'],
    ['1px 1px at 131px 97px', '.45'],
    ['1.5px 1.5px at 201px 23px', '.55'],
    ['1px 1px at 77px 163px', '.35'],
]
    .map(([shape, alpha]) => `radial-gradient(${shape}, rgba(226,232,255,${alpha}), transparent)`)
    .join(', ');

const still = (
    <div
        className="absolute inset-0"
        style={{
            background:
                'linear-gradient(to bottom, #0F0F0F 0%, #0B0D18 12%, #131735 38%, #26254E 56%, #4E3A5C 68%, #7A5058 75%, #A06D5C 78%, #3A2830 84%, #0F0F0F 94%)',
        }}
    >
        <div
            className="absolute inset-x-0 top-0 h-3/5"
            style={{
                backgroundImage: STARS,
                backgroundSize: '241px 199px',
                maskImage: 'linear-gradient(to bottom, transparent, black 25%, black 65%, transparent)',
            }}
        />
    </div>
);

export function EndingSky(props: SceneProps) {
    return <SceneLayer {...props} still={still} load={loadSkyWorld} />;
}
