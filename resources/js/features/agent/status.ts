import { createContext, useCallback, useContext, useEffect, useRef, useState } from 'react';

export type Say = (text: string) => void;

const SayContext = createContext<Say>(() => {});

/** The panel's status region: what is said there is read out by a screen reader. */
export const SayProvider = SayContext.Provider;

export const useSay = (): Say => useContext(SayContext);

/** The text of a polite live region. The region is emptied first, so the same words said twice are read twice. */
export function useStatus(): [string, Say] {
    const [said, setSaid] = useState('');
    const timer = useRef<number | undefined>(undefined);

    const say = useCallback((text: string) => {
        window.clearTimeout(timer.current);
        setSaid('');
        timer.current = window.setTimeout(() => setSaid(text), 60);
    }, []);

    useEffect(() => () => window.clearTimeout(timer.current), []);

    return [said, say];
}

/**
 * Once an action has ended: when the button that was pressed has gone from the page, the focus would fall to the page
 * body. It goes to what took the button's place instead, and the result is said.
 */
export function settledFocus(
    pressed: Pick<Node, 'isConnected'>,
    target: () => Pick<HTMLElement, 'focus'> | null,
    text: () => string,
    say: Say,
): void {
    // After the render that follows the action.
    setTimeout(() => {
        if (pressed.isConnected) return;
        target()?.focus();
        const spoken = text();
        if (spoken !== '') say(spoken);
    }, 0);
}
