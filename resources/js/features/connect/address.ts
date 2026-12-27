/** Whether an address only works on the computer it is typed on, which the apps' own servers cannot reach. */
export function isLocalAddress(address: string): boolean {
    try {
        const { hostname } = new URL(address);
        return (
            hostname === 'localhost' ||
            hostname.endsWith('.localhost') ||
            hostname === '127.0.0.1' ||
            hostname === '[::1]'
        );
    } catch {
        return false;
    }
}
