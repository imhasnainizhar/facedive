// A JSON request to one of the settings actions in docs/architecture/interface-contract.md. The CSRF token travels
// in the XSRF-TOKEN cookie that the server sets; fetch does not send it by itself.

export type FieldErrors = Record<string, string>;
export type Saved<T> = { ok: true; body: T } | { ok: false; message: string; errors: FieldErrors };

const GENERIC = 'Something went wrong. Please try again.';

function xsrfToken(): string {
    const match = /(?:^|; )XSRF-TOKEN=([^;]*)/.exec(document.cookie);
    return match?.[1] === undefined ? '' : decodeURIComponent(match[1]);
}

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === 'object' && value !== null;
}

/** `{ message, errors: { field: string[] } }`, reduced to the first message of each field. */
function fieldErrors(body: unknown): FieldErrors {
    if (!isRecord(body) || !isRecord(body.errors)) return {};
    const found: FieldErrors = {};
    for (const [field, messages] of Object.entries(body.errors)) {
        const message = Array.isArray(messages) ? messages[0] : messages;
        if (typeof message === 'string') found[field] = message;
    }
    return found;
}

export async function patchJson(url: string, data: Record<string, string>): Promise<Saved<unknown>> {
    let response: Response;
    try {
        response = await fetch(url, {
            method: 'PATCH',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json',
                'X-XSRF-TOKEN': xsrfToken(),
                'X-Requested-With': 'XMLHttpRequest',
            },
            body: JSON.stringify(data),
            credentials: 'same-origin',
        });
    } catch {
        return { ok: false, message: 'Could not reach the server.', errors: {} };
    }

    const body: unknown = await response.json().catch(() => null);
    if (response.ok) return { ok: true, body };

    const message = isRecord(body) && typeof body.message === 'string' && body.message !== '' ? body.message : GENERIC;
    return { ok: false, message, errors: fieldErrors(body) };
}
