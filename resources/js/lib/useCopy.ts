import { useRef } from 'react';

/**
 * Copies `text`, which `field` shows. The text is selected first, so it can still be copied by hand when the clipboard
 * is refused. `what` names it in what is said.
 */
export function useCopy<T extends HTMLInputElement | HTMLTextAreaElement>(
    text: string,
    what: string,
    say: (words: string) => void,
) {
    const field = useRef<T>(null);

    async function copy() {
        field.current?.select();
        try {
            await navigator.clipboard.writeText(text);
            say(`${what} copied`);
        } catch {
            say(`${what} selected. Press Control C or Command C to copy it.`);
        }
    }

    return { field, copy };
}
