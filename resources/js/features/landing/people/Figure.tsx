export type Hair = 'crop' | 'bun' | 'curls' | 'long';

type Props = { x: number; y: number; hair: Hair; skin: string; top: string };

const HAIR: Record<Hair, string> = {
    crop: 'M-37 14C-50-24-34-52 0-52S50-24 37 14C24 28-24 28-37 14Z',
    bun: 'M-38 8C-46-28-28-50 0-50S46-28 38 8C28 34-28 34-38 8Z',
    curls: 'M-44 22C-68 20-68-8-55-16C-64-40-42-56-28-50C-22-70 22-70 28-50C42-56 64-40 55-16C68-8 68 20 44 22C40 40 14 36 0 34C-14 36-40 40-44 22Z',
    long: 'M0-54C34-54 50-30 49 4C50 34 62 50 72 84C60 98 44 88 34 100C22 88 10 102 0 92C-10 102-22 88-34 100C-44 88-60 98-72 84C-62 50-50 34-49 4C-50-30-34-54 0-54Z',
};

const BODY = 'M-28 54C-84 66-112 90-119 150L-134 300H134L119 150C112 90 84 66 28 54C18 72-18 72-28 54Z';

export function Figure({ x, y, hair, skin, top }: Props) {
    const rim = `paw-rim-${hair}`;
    const shade = `paw-shade-${hair}`;
    const edge = { stroke: `url(#${rim})`, strokeWidth: 3 };

    return (
        <g transform={`translate(${x} ${y}) scale(0.94)`}>
            <linearGradient id={rim} x1="0" y1="0" x2="1" y2="0.5">
                <stop offset="0" stopColor="#f2bd85" />
                <stop offset="0.45" stopColor="#f2bd85" stopOpacity="0.15" />
                <stop offset="1" stopColor="#f2bd85" stopOpacity="0" />
            </linearGradient>
            <linearGradient id={shade} x1="0" y1="0" x2="1" y2="0.4">
                <stop offset="0" stopColor="#ffd9b0" stopOpacity="0.16" />
                <stop offset="0.5" stopColor="#000" stopOpacity="0" />
                <stop offset="1" stopColor="#000" stopOpacity="0.5" />
            </linearGradient>
            {/* What the person shades of the desk and screen beyond them. */}
            <g fill="#000" fillOpacity="0.32" transform="translate(30 16)">
                <path d={BODY} />
                <ellipse cy="-4" rx="42" ry="49" />
                <path d={HAIR[hair]} />
            </g>
            <path d="M-17 20h34v48h-34Z" fill={skin} />
            <path d="M-17 20h34v48h-34Z" fill={`url(#${shade})`} />
            <path d={BODY} fill={top} />
            <path d={BODY} fill={`url(#${shade})`} {...edge} />
            {hair === 'crop' ? <path d="M-34 60C-52 104 52 104 34 60C16 76-16 76-34 60Z" fill={top} {...edge} /> : null}
            <ellipse cx="-37" cy="6" rx="6" ry="11" fill={skin} />
            <ellipse cx="37" cy="6" rx="6" ry="11" fill={skin} />
            <ellipse cy="-4" rx="38" ry="45" fill={skin} />
            <ellipse cy="-4" rx="38" ry="45" fill={`url(#${shade})`} />
            {hair === 'bun' ? <ellipse cy="-54" rx="22" ry="20" fill="#1d1a20" {...edge} /> : null}
            <path d={HAIR[hair]} fill={hair === 'long' ? '#432c24' : '#1d1a20'} />
            <path d={HAIR[hair]} fill={`url(#${shade})`} {...edge} />
            {hair === 'long' ? (
                <path
                    d="M0-52C-4-20-22 20-34 78M0-52C6-16 4 34 10 80M0-52C20-30 30 20 46 70"
                    fill="none"
                    stroke="#f2bd85"
                    strokeOpacity="0.14"
                    strokeWidth="3"
                    strokeLinecap="round"
                />
            ) : null}
            {hair === 'curls' ? (
                <g fill="#2e2e32" {...edge}>
                    <path d="M-59 6C-66-92 66-92 59 6L50 4C55-74-55-74-50 4Z" />
                    <rect x="-68" y="-8" width="22" height="40" rx="10" />
                    <rect x="46" y="-8" width="22" height="40" rx="10" />
                </g>
            ) : null}
            <rect x="-62" y="178" width="168" height="150" rx="38" fill="#000" fillOpacity="0.4" />
            <rect x="-84" y="172" width="168" height="150" rx="38" fill="#1b1b1f" />
            <rect x="-84" y="172" width="168" height="150" rx="38" fill={`url(#${shade})`} {...edge} />
        </g>
    );
}
