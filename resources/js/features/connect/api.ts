// The connected-apps routes of docs/architecture/connector.md. A change an app made is undone and answered through
// the agent's routes (`agentApi.undoChange`, `agentApi.answerChange`), which serve changes of either source.

import { isChange } from '@/features/agent/api';
import { isListedReport } from '@/features/runs/api';
import { isRecord, isString, send } from '@/lib/http';
import type { Outcome } from '@/lib/http';
import type { AppChange, AppSettingsProps, Connection } from '@/types';

/** A date the browser can read; one it cannot would break whatever formats it. */
const isDate = (value: unknown): value is string => isString(value) && !Number.isNaN(Date.parse(value));

export function isConnection(value: unknown): value is Connection {
    return (
        isRecord(value) &&
        isString(value.id) &&
        isString(value.name) &&
        isString(value.host) &&
        isDate(value.connectedAt) &&
        typeof value.workUnderWay === 'number' &&
        (value.lastUsedAt === null || isDate(value.lastUsedAt))
    );
}

export function isAppChange(value: unknown): value is AppChange {
    const fields = isRecord(value) ? value : {};
    return isChange(value) && isString(fields.app) && isDate(fields.at);
}

/** The props `appSettings` of the page, or null when the page is not what the contract says. */
export function parseAppSettings(body: unknown): AppSettingsProps | null {
    if (!isRecord(body) || !isRecord(body.props) || !isRecord(body.props.appSettings)) return null;
    const { address, connections, asked, changes, more, reported } = body.props.appSettings;
    if (
        !isString(address) ||
        !Array.isArray(connections) ||
        !connections.every(isConnection) ||
        !Array.isArray(asked) ||
        !asked.every(isAppChange) ||
        !Array.isArray(changes) ||
        !changes.every(isAppChange) ||
        !(more === null || isString(more)) ||
        !Array.isArray(reported) ||
        !reported.every(isListedReport)
    ) {
        return null;
    }
    return { address, connections, asked, changes, more, reported };
}

export type ConnectApi = {
    /** Settings > Connected apps as data, for the dialog that sits over another page. `version` is the asset version. */
    loadApps: (version: string | null, after?: string) => Promise<Outcome<AppSettingsProps>>;
    disconnect: (id: string) => Promise<Outcome>;
};

export const connectApi: ConnectApi = {
    loadApps: async (version, after) => {
        const headers: Record<string, string> = { 'X-Inertia': 'true' };
        if (version !== null) headers['X-Inertia-Version'] = version;
        const query = after === undefined ? '' : `?after=${encodeURIComponent(after)}`;
        const result = await send('GET', `/settings/apps${query}`, undefined, { headers });
        if (!result.ok) return result;
        const apps = parseAppSettings(result.value);
        return apps === null
            ? { ok: false, message: 'Something went wrong. Please try again.', code: 'unreadable' }
            : { ok: true, value: apps };
    },
    disconnect: async (id) => {
        const result = await send('DELETE', `/settings/apps/${id}`);
        return result.ok ? { ok: true, value: undefined } : result;
    },
};
