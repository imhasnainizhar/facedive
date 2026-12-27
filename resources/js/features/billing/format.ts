/** Micro-dollars as money. Rounded down, so that what is left is never shown as more than it is. */
export function dollars(micros: number): string {
    const cents = Math.floor(Math.max(0, micros) / 10_000);
    if (cents === 0 && micros > 0) return 'less than US$0.01';
    return `US$${(cents / 100).toFixed(2)}`;
}

/** What a purchase's line says about money given back; null for one that was kept. */
export function refundWords(micros: number, refundedMicros: number): string | null {
    if (refundedMicros <= 0) return null;
    return refundedMicros >= micros ? 'Refunded' : `${dollars(refundedMicros)} refunded`;
}

export function longDate(instant: string, timeZone: string): string {
    const options = { day: 'numeric', month: 'long', year: 'numeric', timeZone } as const;
    return new Intl.DateTimeFormat('en', options).format(new Date(instant));
}
