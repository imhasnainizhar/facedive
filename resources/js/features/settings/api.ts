// A JSON request to one of the settings actions in docs/architecture/interface-contract.md.

import { send } from '@/lib/http';
import type { FieldErrors, Outcome } from '@/lib/http';

export type { FieldErrors };
export type Saved<T> = { ok: true; body: T } | { ok: false; message: string; errors: FieldErrors };

/** A reply as a form wants it: the field's own sentence when the server gave one, `parse` failing as unreadable. */
export function saved<T>(result: Outcome<unknown>, parse: (body: unknown) => T | null, field: string): Saved<T> {
    if (!result.ok) {
        const message = result.errors?.[field] ?? result.message;
        return { ok: false, message, errors: { ...result.errors, [field]: message } };
    }
    const body = parse(result.value);
    return body === null
        ? { ok: false, message: 'Something went wrong. Please try again.', errors: {} }
        : { ok: true, body };
}

export async function patchJson(url: string, data: Record<string, string>): Promise<Saved<unknown>> {
    const result = await send('PATCH', url, data);
    if (result.ok) return { ok: true, body: result.value };
    return { ok: false, message: result.message, errors: result.errors ?? {} };
}
