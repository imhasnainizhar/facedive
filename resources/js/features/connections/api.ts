// The connection and file routes of docs/architecture/slack-and-google.md. Connecting is a visit to /google/connect or
// /slack/connect, not a call.

import { GENERIC, UNREADABLE, isRecord, isString, send } from '@/lib/http';
import type { Outcome } from '@/lib/http';
import type { Integrations, TaskFile } from '@/types';

export function isTaskFile(value: unknown): value is TaskFile {
    return (
        isRecord(value) && isString(value.id) && isString(value.name) && isString(value.mime) && isString(value.link)
    );
}

const isStringOrNull = (value: unknown) => value === null || isString(value);
const isBoolean = (value: unknown) => typeof value === 'boolean';

function isConnections(value: unknown): value is Integrations {
    if (!isRecord(value)) return false;
    const { google, drive, slack } = value;
    return (
        isRecord(google) &&
        isBoolean(google.ready) &&
        isStringOrNull(google.email) &&
        isBoolean(google.trouble) &&
        isStringOrNull(google.syncedAt) &&
        (drive === null ||
            (isRecord(drive) &&
                isBoolean(drive.ready) &&
                isString(drive.pickerKey) &&
                isString(drive.projectNumber) &&
                isString(drive.clientId))) &&
        isRecord(slack) &&
        isBoolean(slack.ready) &&
        isStringOrNull(slack.team) &&
        isBoolean(slack.trouble) &&
        (slack.planMinute === null || typeof slack.planMinute === 'number')
    );
}

/** The prop `connectionSettings` of a page, or null when there is none. */
export function connectionsIn(props: unknown): Integrations | null {
    return isRecord(props) && isConnections(props.connectionSettings) ? props.connectionSettings : null;
}

/** The connections page as data, for whoever is not on it. `version` is the page's asset version. */
export async function loadConnections(version: string | null): Promise<Outcome<Integrations>> {
    const headers: Record<string, string> = { 'X-Inertia': 'true' };
    if (version !== null) headers['X-Inertia-Version'] = version;
    const result = await send('GET', '/settings/connections', undefined, { headers });
    if (!result.ok) return result;
    const found = isRecord(result.value) ? connectionsIn(result.value.props) : null;
    return found === null ? { ok: false, message: GENERIC, code: UNREADABLE } : { ok: true, value: found };
}

/** The address, only if it is https on google.com: nothing else is ever made into a link. */
export function googleLink(link: string | null): string | null {
    if (link === null || !URL.canParse(link)) return null;
    const { protocol, hostname, username, password, port } = new URL(link);
    const onGoogle = hostname === 'google.com' || hostname.endsWith('.google.com');
    return protocol === 'https:' && onGoogle && username === '' && password === '' && port === '' ? link : null;
}

/** The body of POST /tasks/{id}/files: what Google's picker gave. */
export type NewTaskFile = { driveId: string; name: string; mime: string; link: string };

export type ConnectionsApi = {
    disconnectGoogle: () => Promise<Outcome>;
    /** The answer carries what the person has to be told about earlier syncs (BR-GOO-06). */
    syncGoogle: () => Promise<Outcome<string[]>>;
    disconnectSlack: () => Promise<Outcome>;
    setPlanMinute: (planMinute: number | null) => Promise<Outcome>;
    attachFile: (taskId: string, file: NewTaskFile) => Promise<Outcome<TaskFile>>;
    detachFile: (taskId: string, fileId: string) => Promise<Outcome>;
};

async function done(sending: Promise<Outcome<unknown>>): Promise<Outcome> {
    const result = await sending;
    return result.ok ? { ok: true, value: undefined } : result;
}

export const connectionsApi: ConnectionsApi = {
    disconnectGoogle: () => done(send('DELETE', '/google')),
    syncGoogle: async () => {
        const result = await send('POST', '/google/sync');
        if (!result.ok) return result;
        const told = isRecord(result.value) ? result.value.told : undefined;
        return { ok: true, value: Array.isArray(told) ? told.filter(isString) : [] };
    },
    disconnectSlack: () => done(send('DELETE', '/slack')),
    setPlanMinute: (planMinute) => done(send('PATCH', '/slack', { planMinute })),
    attachFile: async (taskId, file) => {
        const result = await send('POST', `/tasks/${taskId}/files`, file);
        if (!result.ok) return result;
        const body = result.value;
        return isRecord(body) && isTaskFile(body.file)
            ? { ok: true, value: body.file }
            : { ok: false, message: GENERIC, code: UNREADABLE };
    },
    detachFile: (taskId, fileId) => done(send('DELETE', `/tasks/${taskId}/files/${fileId}`)),
};
