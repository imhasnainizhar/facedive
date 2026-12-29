import { Desk, Lamp, Shadow, Wall } from './props';

const PAGES: readonly { at: number; from: string; x: number; y: number; turn: number }[] = [
    { at: 0, from: '-70,-190', x: 548, y: 402, turn: -7 },
    { at: 0.15, from: '110,-240', x: 558, y: 394, turn: 6 },
    { at: 0.3, from: '-200,-130', x: 546, y: 386, turn: -3 },
    { at: 0.45, from: '40,-280', x: 554, y: 377, turn: 2 },
];

const BOOKS: readonly [number, number, string][] = [
    [128, 82, '#7a3d36'],
    [154, 102, '#2f507c'],
    [180, 74, '#86642a'],
    [206, 94, '#326648'],
    [250, 86, '#553672'],
];

export function StudentBack() {
    return (
        <g>
            <Wall tint="#d9930d" />
            <Shadow x={330} y={52} width={300} height={240} />
            <rect x="330" y="52" width="300" height="240" rx="8" fill="#151d2b" stroke="#35302d" strokeWidth="6" />
            <path d="M480 52v240M330 172h300" stroke="#35302d" strokeWidth="4" />
            {[
                [372, 90],
                [444, 138],
                [520, 84],
                [588, 126],
                [560, 224],
            ].map(([x, y]) => (
                <circle key={`${x}-${y}`} cx={x} cy={y} r="1.6" fill="#dfe6f2" />
            ))}
            <Shadow x={104} y={176} width={196} height={8} lift={0.4} />
            {BOOKS.map(([x, height, fill]) => (
                <rect key={x} x={x} y={176 - height} width="22" height={height} rx="3" fill={fill} />
            ))}
            <rect x="104" y="176" width="196" height="8" rx="3" fill="#47403a" />
        </g>
    );
}

export function StudentDesk() {
    return (
        <g>
            <Desk />
            <Lamp x={120} />
            <ellipse cx="572" cy="462" rx="80" ry="9" fill="#000" fillOpacity="0.45" />
            {PAGES.map(({ at, from, x, y, turn }) => (
                <g key={at} data-motion data-at={at} data-from={from}>
                    <g transform={`translate(${x} ${y}) rotate(${turn})`}>
                        <rect
                            x="-58"
                            y="0"
                            width="116"
                            height="62"
                            rx="4"
                            fill="#e9e4da"
                            stroke="#000"
                            strokeOpacity="0.3"
                        />
                        <path
                            d="M-42 16h62M-42 30h82M-42 44h50"
                            stroke="#77736b"
                            strokeWidth="4"
                            strokeLinecap="round"
                        />
                    </g>
                </g>
            ))}
        </g>
    );
}
