import { Desk, Monitor, Shadow, Wall } from './props';

const CLIPS: readonly [number, number, string][] = [
    [196, 92, '#28456c'],
    [292, 60, '#492f64'],
    [356, 110, '#2b593f'],
    [470, 52, '#854c1d'],
    [526, 78, '#28456c'],
];
const WAVE = [
    8, 14, 24, 18, 30, 12, 6, 20, 34, 26, 14, 22, 10, 28, 36, 18, 12, 24, 30, 16, 8, 20, 26, 14, 32, 22, 10, 18, 28, 12,
    6, 16, 24, 14, 8,
];

export function EditorBack() {
    return (
        <g>
            <Wall tint="#3f8f8a" />
            {[92, 640].map((x) => (
                <g key={x}>
                    <Shadow x={x} y={226} width={72} height={180} />
                    <g fill="#232327" stroke="#fff" strokeOpacity="0.12">
                        <rect x={x} y="226" width="72" height="180" rx="10" />
                        <circle cx={x + 36} cy="272" r="15" />
                        <circle cx={x + 36} cy="346" r="25" />
                    </g>
                </g>
            ))}
        </g>
    );
}

export function EditorDesk() {
    return (
        <g>
            <Desk />
            <Monitor>
                <rect x="300" y="84" width="200" height="108" rx="6" fill="#12202a" />
                <circle cx="452" cy="116" r="14" fill="#f1c08a" />
                <path d="M300 192v-34l52-30 40 30 38-44 70 58v20Z" fill="#1d3a44" />
                {CLIPS.map(([x, width, fill]) => (
                    <rect
                        key={x}
                        x={x}
                        y="214"
                        width={width}
                        height="42"
                        rx="5"
                        fill={fill}
                        stroke="#fff"
                        strokeOpacity="0.2"
                    />
                ))}
                {WAVE.map((height, i) => (
                    <rect
                        key={i}
                        x={197 + i * 11.6}
                        y={300 - height}
                        width="5"
                        height={height * 2}
                        rx="2.5"
                        fill="#4d9f7b"
                        fillOpacity="0.8"
                    />
                ))}
                <g data-motion data-sweep="180">
                    <path d="M290 204v136" stroke="#f2f2f2" strokeWidth="2" />
                    <path d="M283 200h14l-7 10Z" fill="#f2f2f2" />
                </g>
            </Monitor>
        </g>
    );
}
