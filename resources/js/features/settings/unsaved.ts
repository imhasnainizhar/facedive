import { createContext, useContext, useEffect } from 'react';
import type { SettingsSection } from './sections';

type Edit = { discard: () => void; keptIn: SettingsSection | undefined };
type Sent = { keptIn: SettingsSection | undefined };

/**
 * Holds back a way out of Settings while a field has something that leaving would drop, or a save has no answer yet.
 * `keptIn` names a section that stays mounted: going to another one drops nothing there. `onShow` asks for the
 * section a person has to see.
 */
export function createLeaveGuard(
    onAsk: (asking: boolean) => void,
    onShow: (section: SettingsSection | undefined) => void = () => {},
) {
    const held = new Set<Edit>();
    const sent = new Set<Sent>();
    let asked: { go: () => void; covers: (edit: Edit) => boolean } | null = null;
    let closing: (() => void) | null = null;

    function answered() {
        const question = asked;
        asked = null;
        onAsk(false);
        return question;
    }

    function ask(covers: (edit: Edit) => boolean, go: () => void) {
        if (![...held].some(covers)) return go();
        asked = { go, covers };
        onAsk(true);
    }

    function close(go: () => void) {
        if (sent.size === 0) return ask(() => true, go);
        closing = go;
    }

    return {
        hold(discard: () => void, keptIn?: SettingsSection) {
            const edit = { discard, keptIn };
            held.add(edit);
            return () => void held.delete(edit);
        },
        /** A request that is on its way. Call what this returns with whether it worked; no answer at all is a no. */
        sending(keptIn?: SettingsSection) {
            const request = { keptIn };
            sent.add(request);
            return (ok: boolean) => {
                if (!sent.delete(request) || closing === null) return;
                const go = closing;
                if (ok && sent.size > 0) return;
                closing = null;
                if (ok) close(go);
                else onShow(keptIn);
            };
        },
        /** Closing Settings. */
        leave: close,
        /** Going to another section. */
        change(go: () => void) {
            closing = null;
            ask(
                (edit) => edit.keptIn === undefined,
                () => {
                    // A pane that goes away has nowhere left to show its answer.
                    for (const request of sent) if (request.keptIn === undefined) sent.delete(request);
                    go();
                },
            );
        },
        /** Settings went away some other way, or the person is signing out: a close that waits must not happen. */
        forget() {
            closing = null;
        },
        keep() {
            const question = answered();
            if (question === null) return;
            const edits = [...held].filter(question.covers);
            const section = edits[0]?.keptIn;
            if (section !== undefined && edits.every((edit) => edit.keptIn !== undefined)) onShow(section);
        },
        discard() {
            const question = answered();
            if (question === null) return;
            for (const edit of [...held].filter(question.covers)) {
                edit.discard();
                held.delete(edit);
            }
            question.go();
        },
    };
}

export const LeaveGuard = createContext<ReturnType<typeof createLeaveGuard> | null>(null);

export function useUnsaved(unsaved: boolean, discard: () => void, keptIn?: SettingsSection) {
    const guard = useContext(LeaveGuard);
    useEffect(() => (unsaved ? guard?.hold(discard, keptIn) : undefined), [guard, unsaved, discard, keptIn]);
}
