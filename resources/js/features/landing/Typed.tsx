/** The composer's words: each letter is its own span, so scrolling can type them by opacity alone. */
export function Typed({ text }: { text: string }) {
    return (
        <span className="grid *:[grid-area:1/1]">
            <span data-placeholder data-motion className="text-secondary">
                Ask the agent
            </span>
            <span data-composing data-motion aria-hidden="true" className="opacity-0">
                {Array.from(text, (letter, i) => (
                    <span key={i} data-letter className="opacity-0">
                        {letter}
                    </span>
                ))}
            </span>
        </span>
    );
}

export function typeRequest(root: HTMLElement, share: number, sent: boolean): void {
    const letters = root.querySelectorAll<HTMLElement>('[data-letter]');
    letters.forEach((letter, i) => (letter.style.opacity = i < share * letters.length ? '1' : '0'));
    const composing = root.querySelector<HTMLElement>('[data-composing]');
    if (composing) composing.style.opacity = sent ? '0' : '1';
    const placeholder = root.querySelector<HTMLElement>('[data-placeholder]');
    if (placeholder) placeholder.style.opacity = share === 0 || sent ? '1' : '0';
    const bubble = root.querySelector<HTMLElement>('[data-sent]');
    if (bubble) {
        bubble.style.opacity = sent ? '1' : '0';
        bubble.style.transform = `translateY(${sent ? 0 : 12}px)`;
    }
}
