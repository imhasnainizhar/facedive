// The one place the app calls the server: a JSON request whose CSRF token travels in the XSRF-TOKEN cookie that the
// server sets, and whose failure comes back as a sentence a person can read.

/** The first sentence the server gave for each field of a refused form. */
export type FieldErrors = Record<string, string>;
export type Failure = {
    ok: false;
    message: string;
    code: string | null;
    /** The HTTP status; absent when no answer came or the answer could not be read. */
    status?: number;
    errors?: FieldErrors;
    /** The parsed body of a 409, for a caller whose conflict carries data (a run plan already stored). */
    body?: unknown;
};
export type Outcome<T = undefined> = { ok: true; value: T } | Failure;

/** The code of a failure that says the thing is no longer there. */
export const GONE = 'gone';
/** The code of a failure for which no answer came: the request may or may not have been stored. */
export const OFFLINE = 'offline';
/** The code of a success whose body is not what the contract says: the request was stored, the answer is lost. */
export const UNREADABLE = 'unreadable';

export const GENERIC = 'Something went wrong. Please try again.';

export function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === 'object' && value !== null;
}

export const isString = (value: unknown): value is string => typeof value === 'string';
export const isNumber = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);
/** A date the browser can read; one it cannot would break whatever formats it. */
export const isDate = (value: unknown): value is string => isString(value) && !Number.isNaN(Date.parse(value));

/** A success whose body is not what the contract says. */
export const unexpected: Failure = { ok: false, message: GENERIC, code: UNREADABLE };

/** The reply's body when it is an object that `holds` approves, else a failure. */
export async function checked<T>(
    sending: Promise<Outcome<unknown>>,
    holds: (body: Record<string, unknown>) => T | null,
): Promise<Outcome<T>> {
    const result = await sending;
    if (!result.ok) return result;
    const value = isRecord(result.value) ? holds(result.value) : null;
    return value === null ? unexpected : { ok: true, value };
}

/** For a reply whose body is nothing to anyone. */
export async function done(sending: Promise<Outcome<unknown>>): Promise<Outcome> {
    const result = await sending;
    return result.ok ? { ok: true, value: undefined } : result;
}

/** A page's props as data, for whoever is not on it. `version` is the asset version of the page that asks. */
export function loadPageProps(path: string, version: string | null): Promise<Outcome<Record<string, unknown>>> {
    const headers = { 'X-Inertia': 'true', ...(version === null ? {} : { 'X-Inertia-Version': version }) };
    return checked(send('GET', path, undefined, { headers }), ({ props }) => (isRecord(props) ? props : null));
}

export function xsrfToken(): string {
    const match = /(?:^|; )XSRF-TOKEN=([^;]*)/.exec(document.cookie);
    return match?.[1] === undefined ? '' : decodeURIComponent(match[1]);
}

/** Whether the server may have stored the request although the person got no usable answer. */
export function mayBeStored(failed: Failure): boolean {
    return failed.code === OFFLINE || failed.code === UNREADABLE || (failed.status ?? 0) >= 500;
}

/** The sentences for a caller whose things have a better name than "that". */
export type Words = { gone?: string; forbidden?: string };

function fieldErrors(body: unknown): FieldErrors | undefined {
    if (!isRecord(body) || !isRecord(body.errors)) return undefined;
    const found: FieldErrors = {};
    for (const [field, messages] of Object.entries(body.errors)) {
        const message = Array.isArray(messages) ? messages[0] : messages;
        if (isString(message) && message !== '') found[field] = message;
    }
    return found;
}

/** The sentence and code of a refused request: the server's own when it gave one. */
export function failure(
    status: number,
    body: unknown,
    { gone = 'That no longer exists.', forbidden }: Words = {},
): Failure {
    if (status === 404) return { ok: false, message: gone, code: GONE, status };
    const errors = fieldErrors(body);
    const withErrors = { ...(errors === undefined ? {} : { errors }), ...(status === 409 ? { body } : {}) };
    if (isRecord(body) && isString(body.message) && body.message !== '') {
        return {
            ok: false,
            message: body.message,
            code: isString(body.code) ? body.code : null,
            status,
            ...withErrors,
        };
    }
    return {
        ok: false,
        message: status === 403 && forbidden !== undefined ? forbidden : GENERIC,
        code: null,
        status,
        ...withErrors,
    };
}

export type Options = Words & { headers?: Record<string, string> };

export async function send(
    method: string,
    path: string,
    body?: unknown,
    { headers, ...words }: Options = {},
): Promise<Outcome<unknown>> {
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
                ...headers,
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
    return response.ok ? { ok: true, value: parsed } : failure(response.status, parsed, words);
}
