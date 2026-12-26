// The JSON request every feature sends: the CSRF token travels in the XSRF-TOKEN cookie that the server sets, and
// every failure comes back as a sentence a person can read.

export type Failure = { ok: false; message: string; code: string | null };
export type Outcome<T = undefined> = { ok: true; value: T } | Failure;

/** The code of a failure that says the thing is no longer there. */
export const GONE = 'gone';
/** The code of a failure for which no answer came: the request may or may not have been stored. */
export const OFFLINE = 'offline';

export const GENERIC = 'Something went wrong. Please try again.';

export function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === 'object' && value !== null;
}

export const isString = (value: unknown): value is string => typeof value === 'string';

export function xsrfToken(): string {
    const match = /(?:^|; )XSRF-TOKEN=([^;]*)/.exec(document.cookie);
    return match?.[1] === undefined ? '' : decodeURIComponent(match[1]);
}

/** The sentence and code of a refused request: the server's own when it gave one. */
export function failure(status: number, body: unknown, gone = 'That no longer exists.'): Failure {
    if (status === 404) return { ok: false, message: gone, code: GONE };
    if (isRecord(body) && isString(body.message) && body.message !== '') {
        return { ok: false, message: body.message, code: isString(body.code) ? body.code : null };
    }
    return { ok: false, message: GENERIC, code: null };
}

/** `gone` is the sentence for a 404, for a caller whose things have a better name than "that". */
export async function send(method: string, path: string, body?: unknown, gone?: string): Promise<Outcome<unknown>> {
    let response: Response;
    let text: string;
    try {
        response = await fetch(path, {
            method,
            credentials: 'same-origin',
            headers: {
                Accept: 'application/json',
                'Content-Type': 'application/json',
                'X-Requested-With': 'XMLHttpRequest',
                'X-XSRF-TOKEN': xsrfToken(),
            },
            body: body === undefined ? null : JSON.stringify(body),
        });
        text = await response.text();
    } catch {
        return {
            ok: false,
            message: 'Could not reach the server. Check your connection and try again.',
            code: OFFLINE,
        };
    }

    let parsed: unknown = null;
    if (text !== '') {
        try {
            parsed = JSON.parse(text);
        } catch {
            parsed = null;
        }
    }
    return response.ok ? { ok: true, value: parsed } : failure(response.status, parsed, gone);
}
