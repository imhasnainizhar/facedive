// The settings routes of the AI agent (docs/architecture/agent.md). A key is only ever sent from here and never kept:
// nothing in this file, in the page props or in storage holds one after the request has gone.
import { isModel, isProvider } from '@/features/agent/api';
import { isRecord, send } from '@/lib/http';
import type { Model, Provider, ProviderState } from '@/types';
import { saved } from './api';
import type { Saved } from './api';

export type AiState = { providers: ProviderState[]; localServer: boolean };
export type KeyChange = { provider: ProviderState; model: Model | null };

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

/** The providers after one key was saved or removed, built on the list as it is now, not as the save began with. */
export function withKeyChange(ai: AiState, { provider }: KeyChange): AiState {
    const known = ai.providers.some(({ id }) => id === provider.id);
    return {
        ...ai,
        providers: known
            ? ai.providers.map((entry) => (entry.id === provider.id ? provider : entry))
            : [...ai.providers, provider],
    };
}

/** Whether the agent can answer: a key is saved or the installation has a local server. */
export const isReady = ({ localServer, providers }: AiState): boolean =>
    localServer || providers.some(({ connected }) => connected);

function parseKeyChange(body: unknown): KeyChange | null {
    if (!isRecord(body) || !isProviderState(body.provider)) return null;
    if (body.model !== null && !isModel(body.model)) return null;
    return { provider: body.provider, model: body.model };
}

/** The AI settings page as data, for the dialog that sits over another page. `version` is the page's asset version. */
export async function loadAi(version: string | null): Promise<Saved<AiState>> {
    const headers: Record<string, string> = { 'X-Inertia': 'true' };
    if (version !== null) headers['X-Inertia-Version'] = version;
    return saved(await send('GET', '/settings/ai', undefined, { headers }), parseAiState, 'ai');
}

export async function saveKey(provider: Provider, key: string): Promise<Saved<KeyChange>> {
    return saved(await send('PUT', `/settings/ai/keys/${provider}`, { key }), parseKeyChange, 'key');
}

export async function removeKey(provider: Provider): Promise<Saved<KeyChange>> {
    return saved(await send('DELETE', `/settings/ai/keys/${provider}`), parseKeyChange, 'key');
}

export async function chooseModel(model: Pick<Model, 'provider' | 'id'>): Promise<Saved<{ model: Model }>> {
    const result = await send('PATCH', '/settings/ai', { provider: model.provider, id: model.id });
    return saved(result, (body) => (isRecord(body) && isModel(body.model) ? { model: body.model } : null), 'id');
}
