import { Desk, Lamp, Monitor, Shadow, Wall } from './props';

const CODE: readonly [number, number, string][] = [
    [0, 62, '#7fb0ea'],
    [16, 110, '#8a8a8a'],
    [32, 76, '#c9a0dc'],
    [32, 128, '#8a8a8a'],
    [48, 54, '#8fc9a8'],
    [32, 96, '#8a8a8a'],
    [16, 40, '#c9a0dc'],
    [0, 30, '#7fb0ea'],
    [0, 88, '#8a8a8a'],
    [16, 120, '#8fc9a8'],
];

export function DeveloperBack() {
    return (
        <g>
            <Wall tint="#5d86c4" />
            <Shadow x={96} y={36} width={190} height={250} />
            <rect x="96" y="36" width="190" height="250" rx="8" fill="#141c2c" stroke="#35302d" strokeWidth="6" />
            <path d="M191 36v250M96 160h190" stroke="#35302d" strokeWidth="4" />
            <path d="M153 66a17 17 0 1 0 15 26a14 14 0 0 1-15-26Z" fill="#dfe6f2" />
            {[
                [225, 66],
                [250, 120],
                [215, 210],
                [130, 190],
                [262, 244],
                [160, 250],
            ].map(([x, y]) => (
                <circle key={`${x}-${y}`} cx={x} cy={y} r="1.6" fill="#dfe6f2" />
            ))}
        </g>
    );
}

export function DeveloperDesk() {
    return (
        <g>
            <Desk />
            <Monitor>
                <rect x="182" y="82" width="216" height="266" rx="6" fill="#0f0f11" />
                <rect x="404" y="82" width="214" height="266" rx="6" fill="#0b0b0c" />
                {CODE.map(([indent, width, fill], i) => (
                    <rect
                        key={i}
                        x={198 + indent}
                        y={102 + i * 23}
                        width={width}
                        height="7"
                        rx="3.5"
                        fill={fill}
                        fillOpacity="0.75"
                    />
                ))}
                {[96, 140, 70, 120, 156, 90].map((width, i) => (
                    <g key={i} transform={`translate(420 ${104 + i * 26})`}>
                        <path d="M0 0l5 4-5 4" fill="none" stroke="#8fc9a8" strokeWidth="1.8" />
                        <rect x="14" y="1" width={width} height="6" rx="3" fill="#a3a3a3" fillOpacity="0.55" />
                    </g>
                ))}
                <rect className="paw-caret" x="420" y="262" width="9" height="15" fill="#f2f2f2" />
            </Monitor>
            <Lamp x={104} />
            <ellipse cx="606" cy="452" rx="34" ry="6" fill="#000" fillOpacity="0.45" />
            <path
                d="M576 422h36v30h-36ZM612 428c16 0 16 18 0 18"
                fill="#343236"
                stroke="#f2bd85"
                strokeOpacity="0.45"
            />
        </g>
    );
}
