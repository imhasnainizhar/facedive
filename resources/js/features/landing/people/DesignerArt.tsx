import { Desk, Edge, Lamp, Shadow, Wall } from './props';

function Pin({
    at,
    from,
    x,
    y,
    children,
}: {
    at: number;
    from: string;
    x: number;
    y: number;
    children: React.ReactNode;
}) {
    return (
        <g data-motion data-at={at} data-from={from}>
            <g transform={`translate(${x} ${y})`}>
                {children}
                <circle cx="0" cy="0" r="4.5" fill="#e8e8e8" />
            </g>
        </g>
    );
}

export function DesignerBack() {
    return <Wall tint="#a27ebd" />;
}

export function DesignerDesk() {
    return (
        <g>
            <Desk />
            <Edge />
            <Shadow x={150} y={30} width={490} height={340} />
            <rect x="150" y="30" width="490" height="340" rx="10" fill="#1f1e22" stroke="url(#paw-edge)" />
            <Pin at={0} from="-90,-50" x={240} y={60}>
                <rect x="-60" y="8" width="120" height="150" rx="4" fill="#232226" />
                <circle cy="62" r="34" fill="#cc6c9f" />
                <path d="M-36 138L0 82l36 56Z" fill="#7fb0ea" fillOpacity="0.85" />
            </Pin>
            <Pin at={0.1} from="0,-90" x={388} y={56}>
                {['#e85e62', '#d9730d', '#e8c56a', '#4d9f7b'].map((colour, i) => (
                    <rect key={colour} x={-66 + i * 34} y="10" width="30" height="62" rx="4" fill={colour} />
                ))}
            </Pin>
            <Pin at={0.2} from="110,-60" x={540} y={70}>
                <rect x="-58" y="6" width="116" height="100" rx="4" fill="#e9e4da" />
                <path
                    d="M-40 80c10-50 30-60 42-30s24 24 38-14M-40 92h80"
                    fill="none"
                    stroke="#3a3a3e"
                    strokeWidth="2.5"
                    strokeLinecap="round"
                />
            </Pin>
            <Pin at={0.3} from="-80,70" x={384} y={168}>
                <rect x="-62" y="8" width="124" height="136" rx="4" fill="#232226" />
                <path d="M-42 124V44h30a24 24 0 0 1 0 48h-30" fill="none" stroke="#f2f2f2" strokeWidth="9" />
                <rect x="12" y="102" width="34" height="22" rx="11" fill="#d9730d" />
            </Pin>
            <Pin at={0.4} from="80,80" x={532} y={208}>
                <rect x="-70" y="8" width="140" height="92" rx="4" fill="#2a2830" />
                <rect x="-56" y="24" width="60" height="60" rx="30" fill="none" stroke="#8fc9a8" strokeWidth="3" />
                <path d="M18 30h38M18 48h38M18 66h24" stroke="#8a8a8a" strokeWidth="5" strokeLinecap="round" />
            </Pin>
            <Pin at={0.45} from="-60,90" x={236} y={246}>
                <rect x="-56" y="6" width="112" height="84" rx="4" fill="#e9e4da" />
                <path d="M-36 70V30h72v40ZM-36 46h72M-10 46v24" fill="none" stroke="#3a3a3e" strokeWidth="2.5" />
            </Pin>
            <Lamp x={104} />
            <path d="M566 440l90-6 3 8-90 6Z" fill="#000" fillOpacity="0.4" />
            <path d="M560 434l90-6 2 8-90 6Z" fill="#6a625c" />
        </g>
    );
}
