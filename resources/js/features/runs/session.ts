// Which sign-in the page is serving. A reply that was asked for in an earlier one is for someone else (BR-ACC-08).

let current = 0;

/** Taken before a request goes out; compare it with `sameSession` when the reply comes. */
export const sessionNow = (): number => current;
export const sameSession = (then: number): boolean => then === current;
/** The person signed out or another signed in. */
export const endSession = (): void => void (current += 1);
