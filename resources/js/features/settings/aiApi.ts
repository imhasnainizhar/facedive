// The settings routes of the AI agent (docs/architecture/agent.md). A key is only ever sent from here and never kept:
// nothing in this file, in the page props or in storage holds one after the request has gone.
import { isRecord, xsrfToken } from '@/lib/http';
import type { Model, Provider, ProviderState } from '@/types';

export { isRecord };
import type { Saved } from './api';

export type AiState = { providers: ProviderState[]; localServer: boolean };
export type KeyChange = { provider: ProviderState; model: Model | null };

const GENERIC = 'Something went wrong. Please try again.';
const PROVIDERS: readonly Provider[] = ['anthropic', 'openai', 'google', 'local'];

export function isProvider(value: unknown): value is Provider {
    return PROVIDERS.some((provider) => provider === value);
}

export function isModel(value: unknown): value is Model {
    return (
        isRecord(value) && isProvider(value.provider) && typeof value.id === 'string' && typeof value.name === 'string'
    );
}

function isProviderState(value: unknown): value is ProviderState {
    return (
        isRecord(value) &&
        isProvider(value.id) &&
        typeof value.connected === 'boolean' &&
        (value.lastFour === null || typeof value.lastFour === 'string')
    );
}

export function parseAiState(body: unknown): AiState | null {
    if (!isRecord(body) || !isRecord(body.props) || !isRecord(body.props.ai)) return null;
    const { providers, localServer } = body.props.ai;
    if (!Array.isArray(providers) || !providers.every(isProviderState) || typeof localServer !== 'boolean') return null;
    return { providers, localServer };
}

function parseKeyChange(body: unknown): KeyChange | null {
    if (!isRecord(body) || !isProviderState(body.provider)) return null;
    if (body.model !== null && !isModel(body.model)) return null;
    return { provider: body.provider, model: body.model };
}

/** The sentence the server gave: the field's own, else the page's, else a plain one. */
function sentence(body: unknown, field: string): string {
    if (isRecord(body) && isRecord(body.errors)) {
        const messages = body.errors[field];
        const first = Array.isArray(messages) ? messages[0] : messages;
        if (typeof first === 'string' && first !== '') return first;
    }
    return isRecord(body) && typeof body.message === 'string' && body.message !== '' ? body.message : GENERIC;
}

async function send<T>(
    method: 'GET' | 'PUT' | 'PATCH' | 'DELETE',
    url: string,
    options: { data?: Record<string, string>; headers?: Record<string, string>; field: string },
    parse: (body: unknown) => T | null,
): Promise<Saved<T>> {
    let response: Response;
    try {
        response = await fetch(url, {
            method,
            headers: {
                Accept: 'application/json',
                'X-XSRF-TOKEN': xsrfToken(),
                'X-Requested-With': 'XMLHttpRequest',
                ...(options.data === undefined ? {} : { 'Content-Type': 'application/json' }),
                ...options.headers,
            },
            ...(options.data === undefined ? {} : { body: JSON.stringify(options.data) }),
            credentials: 'same-origin',
        });
    } catch {
        return { ok: false, message: 'Could not reach the server.', errors: {} };
    }

    const body: unknown = await response.json().catch(() => null);
    if (response.ok) {
        const parsed = parse(body);
        if (parsed !== null) return { ok: true, body: parsed };
        return { ok: false, message: GENERIC, errors: {} };
    }
    const message = sentence(body, options.field);
    return { ok: false, message, errors: { [options.field]: message } };
}

/** The AI settings page as data, for the dialog that sits over another page. `version` is the page's asset version. */
export function loadAi(version: string | null): Promise<Saved<AiState>> {
    const headers: Record<string, string> = { 'X-Inertia': 'true' };
    if (version !== null) headers['X-Inertia-Version'] = version;
    return send('GET', '/settings/ai', { headers, field: 'ai' }, parseAiState);
}

export function saveKey(provider: Provider, key: string): Promise<Saved<KeyChange>> {
    return send('PUT', `/settings/ai/keys/${provider}`, { data: { key }, field: 'key' }, parseKeyChange);
}

export function removeKey(provider: Provider): Promise<Saved<KeyChange>> {
    return send('DELETE', `/settings/ai/keys/${provider}`, { field: 'key' }, parseKeyChange);
}

export function chooseModel(model: Pick<Model, 'provider' | 'id'>): Promise<Saved<{ model: Model }>> {
    return send('PATCH', '/settings/ai', { data: { provider: model.provider, id: model.id }, field: 'id' }, (body) =>
        isRecord(body) && isModel(body.model) ? { model: body.model } : null,
    );
}
