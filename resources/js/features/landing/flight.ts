import { smoothstep } from '@/lib/math';
import { mix, paint } from './motion';

/** The flyer's point is the copy's centre, measured from the stage. */
export function fly(flyer: HTMLElement, from: DOMRect, to: DOMRect, stage: DOMRect, lift: number, travel: number) {
    const arc = Math.sin(travel * Math.PI);
    const x = mix(from.left + from.width / 2, to.left + to.width / 2, travel) - stage.left;
    const y = mix(from.top + from.height / 2, to.top + to.height / 2, travel) - stage.top - arc * 120 - lift * 6;
    paint(
        flyer,
        `translate(${x}px, ${y}px) perspective(900px) translateZ(${lift * 30 + arc * 130}px) rotateX(${arc * 14}deg) rotateY(${arc * -22}deg)`,
        lift > 0 && travel < 1 ? 1 : 0,
    );
    const card = flyer.querySelector<HTMLElement>('[data-face="card"]');
    const block = flyer.querySelector<HTMLElement>('[data-face="block"]');
    if (card) {
        card.style.width = `${from.width}px`;
        paint(
            card,
            `translate(-50%, -50%) scale(${mix(1, Math.min(1, to.width / from.width), travel)})`,
            1 - smoothstep(0.55, 0.68, travel),
        );
    }
    if (block) {
        block.style.width = `${to.width}px`;
        block.style.height = `${to.height}px`;
        paint(block, `translate(-50%, -50%) scale(${mix(1.4, 1, travel)})`, smoothstep(0.45, 0.58, travel));
    }
}

export function land(block: HTMLElement, arrived: boolean, settle: number) {
    paint(block, `scale(${1 + 0.09 * (1 - settle) * Math.cos(settle * Math.PI * 2)})`, arrived ? 1 : 0);
    paint(block.querySelector<HTMLElement>('[data-glow]'), '', arrived ? 1 - smoothstep(0.55, 1, settle) : 0);
}
