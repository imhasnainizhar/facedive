// Google's file picker (docs/architecture/slack-and-google.md). Google's two scripts are asked for only here, when a
// person presses to attach a file; the token they give stays in this call. Facedive sees the picked file only
// (scope drive.file, BR-CON-04).

import type { NewTaskFile } from './api';
import type { Integrations } from '@/types';

const PICKER_SCRIPT = 'https://apis.google.com/js/api.js';
const SIGN_IN_SCRIPT = 'https://accounts.google.com/gsi/client';
const SCOPE = 'https://www.googleapis.com/auth/drive.file';

export type DriveApp = Pick<NonNullable<Integrations['drive']>, 'pickerKey' | 'projectNumber' | 'clientId'>;

type PickerData = { action: string; docs?: { id: string; name: string; mimeType: string; url: string }[] };
type Picker = { setVisible: (visible: boolean) => void; dispose: () => void };
type PickerBuilder = {
    setDeveloperKey: (key: string) => PickerBuilder;
    setAppId: (id: string) => PickerBuilder;
    setOAuthToken: (token: string) => PickerBuilder;
    addView: (view: unknown) => PickerBuilder;
    setCallback: (callback: (data: PickerData) => void) => PickerBuilder;
    build: () => Picker;
};
type TokenClient = { requestAccessToken: () => void };
type Google = {
    accounts: {
        oauth2: {
            initTokenClient: (config: {
                client_id: string;
                scope: string;
                callback: (response: { access_token?: string; error?: string }) => void;
                error_callback: (error: { type?: string }) => void;
            }) => TokenClient;
        };
    };
    picker: {
        PickerBuilder: new () => PickerBuilder;
        View: new (viewId: string) => unknown;
        ViewId: { DOCS: string };
    };
};
type GoogleWindow = Window & { gapi?: { load: (api: string, loaded: () => void) => void }; google?: Google };

/** Google's window did not give a file, with the sentence that says why. */
export class PickerProblem extends Error {}

const UNREACHABLE = 'Could not load Google Drive. Check your connection and try again.';
const REFUSED = 'Google did not let Facedive open your Drive. Try again.';

function addScript(src: string): Promise<void> {
    return new Promise((resolve, reject) => {
        const script = document.createElement('script');
        script.src = src;
        script.onload = () => resolve();
        script.onerror = () => {
            script.remove();
            reject(new PickerProblem(UNREACHABLE));
        };
        document.head.append(script);
    });
}

async function fetchGoogle(): Promise<Google> {
    const page = window as GoogleWindow;
    await Promise.all([addScript(PICKER_SCRIPT), addScript(SIGN_IN_SCRIPT)]);
    const { gapi } = page;
    if (gapi === undefined) throw new PickerProblem(UNREACHABLE);
    await new Promise<void>((resolve) => gapi.load('picker', resolve));
    if (page.google === undefined) throw new PickerProblem(UNREACHABLE);
    return page.google;
}

let loading: Promise<Google> | null = null;

/** Once per page; a failed try is forgotten so the next press asks again. */
function loadGoogle(): Promise<Google> {
    loading ??= fetchGoogle().catch((error: unknown) => {
        loading = null;
        throw error;
    });
    return loading;
}

function accessToken(google: Google, clientId: string): Promise<string | null> {
    return new Promise((resolve, reject) => {
        google.accounts.oauth2
            .initTokenClient({
                client_id: clientId,
                scope: SCOPE,
                callback: ({ access_token, error }) =>
                    error === undefined && access_token !== undefined
                        ? resolve(access_token)
                        : reject(new PickerProblem(REFUSED)),
                error_callback: ({ type }) => {
                    if (type === 'popup_closed') resolve(null);
                    else if (type === 'popup_failed_to_open') {
                        reject(new PickerProblem('Your browser blocked Google\u2019s window. Press Attach again.'));
                    } else reject(new PickerProblem(REFUSED));
                },
            })
            .requestAccessToken();
    });
}

/** The picked file; null when the person closes Google's window, or moves on (`wanted`) before it opens. An open
 * window stays. */
export async function pickDriveFile(app: DriveApp, wanted: () => boolean): Promise<NewTaskFile | null> {
    const google = await loadGoogle();
    if (!wanted()) return null;
    const token = await accessToken(google, app.clientId);
    if (token === null || !wanted()) return null;

    return new Promise((resolve, reject) => {
        const picker = new google.picker.PickerBuilder()
            .setDeveloperKey(app.pickerKey)
            .setAppId(app.projectNumber)
            .setOAuthToken(token)
            .addView(new google.picker.View(google.picker.ViewId.DOCS))
            .setCallback((data) => {
                if (data.action !== 'picked' && data.action !== 'cancel' && data.action !== 'error') return;
                picker.dispose();
                const file = data.docs?.[0];
                if (data.action === 'error') reject(new PickerProblem(UNREACHABLE));
                else if (data.action === 'cancel' || file === undefined) resolve(null);
                else resolve({ driveId: file.id, name: file.name, mime: file.mimeType, link: file.url });
            })
            .build();
        picker.setVisible(true);
    });
}
