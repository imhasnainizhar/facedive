// The connection and file routes of docs/architecture/slack-and-google.md. Connecting is a visit to /google/connect or
// /slack/connect, not a call.

import { GENERIC, UNREADABLE, isRecord, isString, send } from '@/lib/http';
import type { Outcome } from '@/lib/http';
import type { TaskFile } from '@/types';

export function isTaskFile(value: unknown): value is TaskFile {
    return (
        isRecord(value) && isString(value.id) && isString(value.name) && isString(value.mime) && isString(value.link)
    );
}

/** The body of POST /tasks/{id}/files: what Google's picker gave. */
export type NewTaskFile = { driveId: string; name: string; mime: string; link: string };

export type ConnectionsApi = {
    disconnectGoogle: () => Promise<Outcome>;
    syncGoogle: () => Promise<Outcome>;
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
    syncGoogle: () => done(send('POST', '/google/sync')),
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
