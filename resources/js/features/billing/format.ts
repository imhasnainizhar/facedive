/** Micro-dollars as money. Rounded down, so that what is left is never shown as more than it is. */
export function dollars(micros: number): string {
    const cents = Math.floor(Math.max(0, micros) / 10_000);
    if (cents === 0 && micros > 0) return 'less than US$0.01';
    return `US$${(cents / 100).toFixed(2)}`;
}

export function longDate(instant: string, timeZone: string): string {
    const options = { day: 'numeric', month: 'long', year: 'numeric' } as const;
    try {
        return new Intl.DateTimeFormat('en', { ...options, timeZone }).format(new Date(instant));
    } catch {
        return new Intl.DateTimeFormat('en', options).format(new Date(instant));
    }
}
