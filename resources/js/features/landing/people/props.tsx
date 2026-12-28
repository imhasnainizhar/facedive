function Glow({ x, y, r, colour }: { x: number; y: number; r: number; colour: string }) {
    const id = `paw-glow-${x}-${y}-${colour.slice(1)}`;

    return (
        <g className="paw-glow">
            <radialGradient id={id}>
                <stop offset="0" stopColor={colour} stopOpacity="0.24" />
                <stop offset="1" stopColor={colour} stopOpacity="0" />
            </radialGradient>
            {/* Kept inside the drawing, so no edge of it is ever cut. */}
            <ellipse cx={x} cy={y} rx={r} ry={Math.min(r, y, 540 - y)} fill={`url(#${id})`} />
        </g>
    );
}

export function Wall({ tint }: { tint: string }) {
    const id = `paw-wall-${tint.slice(1)}`;

    return (
        <g>
            <linearGradient id={id} x1="0" y1="0" x2="1" y2="1">
                <stop offset="0" stopColor="#2a2522" />
                <stop offset="0.55" stopColor="#19191c" />
                <stop offset="1" stopColor="#101012" />
            </linearGradient>
            <rect x="-40" y="0" width="880" height="540" fill={`url(#${id})`} />
            <Glow x={400} y={220} r={320} colour={tint} />
        </g>
    );
}

/** A soft shadow, thrown down and to the right of whatever stands at these bounds; `lift` is how far off the wall. */
export function Shadow(at: { x: number; y: number; width: number; height: number; lift?: number }) {
    const { x, y, width, height, lift = 1 } = at;

    return (
        <g fill="#000" fillOpacity="0.075">
            {[-8, -4, 0, 4, 8, 12].map((spread) => (
                <rect
                    key={spread}
                    x={x + 20 * lift - spread * lift}
                    y={y + 22 * lift - spread * lift}
                    width={width + spread * 2 * lift}
                    height={height + spread * 2 * lift}
                    rx={Math.max(0, 14 + spread) * lift}
                />
            ))}
        </g>
    );
}

export function Edge() {
    return (
        <linearGradient id="paw-edge" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#f3d3b0" stopOpacity="0.55" />
            <stop offset="0.5" stopColor="#fff" stopOpacity="0.1" />
            <stop offset="1" stopColor="#fff" stopOpacity="0.04" />
        </linearGradient>
    );
}

export function Desk() {
    return (
        <g>
            <linearGradient id="paw-desk" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0" stopColor="#453a31" />
                <stop offset="0.5" stopColor="#2a2624" />
                <stop offset="1" stopColor="#1a1a1c" />
            </linearGradient>
            <path d="M70 404H730L850 478H-50Z" fill="url(#paw-desk)" />
            <path d="M70 404H730" stroke="#fff" strokeOpacity="0.08" />
            <path d="M-50 478H850V492H-50Z" fill="#17171a" />
            <path d="M-50 478H850" stroke="#f3d3b0" strokeOpacity="0.28" />
        </g>
    );
}

export function Lamp({ x }: { x: number }) {
    return (
        <g>
            {/* The light is placed on the whole drawing, so its height is cut to fit there. */}
            <Glow x={x + 40} y={340} r={170} colour="#e8a564" />
            <g transform={`translate(${x} 432)`}>
                <ellipse cx="18" cy="2" rx="40" ry="7" fill="#000" fillOpacity="0.45" />
                <path d="M0 0L-18-78L22-128" fill="none" stroke="#56524f" strokeWidth="6" strokeLinecap="round" />
                <path d="M12-142L52-126L44-108L6-124Z" fill="#3a3634" />
                <path d="M14-118L42-106" stroke="#ffd9a8" strokeWidth="4" strokeLinecap="round" />
                <rect x="-24" y="-7" width="48" height="8" rx="4" fill="#47433f" />
            </g>
        </g>
    );
}

export function Monitor({ children }: { children: React.ReactNode }) {
    return (
        <g>
            <Edge />
            <Shadow x={170} y={70} width={460} height={290} />
            <ellipse cx="420" cy="430" rx="96" ry="10" fill="#000" fillOpacity="0.45" />
            <path d="M372 350h56l8 72h-72Z" fill="#242428" />
            <rect x="344" y="418" width="112" height="9" rx="4" fill="#323236" />
            <rect x="170" y="70" width="460" height="290" rx="14" fill="#161618" stroke="url(#paw-edge)" />
            {children}
        </g>
    );
}
