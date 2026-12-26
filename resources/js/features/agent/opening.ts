let showing = false;

/** True for the panel the person just opened; false for the panel the next page draws while it is already showing. */
export function isOpening(): boolean {
    const first = !showing;
    showing = true;
    return first;
}

export function wasClosed(): void {
    showing = false;
}
