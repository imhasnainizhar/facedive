// The Drive files of one task: open, remove, attach. Each change is sent at once; there is nothing to save.

import { usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { Button, Icon, useToast } from '@/components/ui';
import { Spinner } from '@/components/ui/Spinner';
import type { Outcome } from '@/lib/http';
import type { Integrations, SharedProps, TaskFile } from '@/types';
import { googleLink, loadConnections } from './api';
import type { NewTaskFile } from './api';
import { PickerProblem, pickDriveFile } from './picker';

/** The most files one task holds (BR-DRV-01). */
const MAX_FILES = 10;

type Props = {
    files: readonly TaskFile[];
    /** The task's title, for a refusal that arrives after the panel has gone. */
    title: string;
    onAttach: (file: NewTaskFile) => Promise<Outcome>;
    onDetach: (fileId: string) => Promise<Outcome>;
};

/** Whether this person may attach here, asked when a task is opened. Null while unknown. */
function useDrive(): { drive: Integrations['drive']; failed: boolean; retry: () => void } | null {
    const page = usePage<SharedProps>();
    const paused = page.props.user?.plan === 'basic';
    const [state, setState] = useState<{ drive: Integrations['drive']; failed: boolean } | null>(null);
    const [attempt, setAttempt] = useState(0);
    const version = page.version ?? null;

    useEffect(() => {
        if (paused) return;
        let current = true;
        void loadConnections(version).then((result) => {
            if (!current) return;
            setState(result.ok ? { drive: result.value.drive, failed: false } : { drive: null, failed: true });
        });
        return () => {
            current = false;
        };
    }, [paused, version, attempt]);

    if (paused || state === null) return null;
    return {
        ...state,
        retry: () => {
            setState(null);
            setAttempt((count) => count + 1);
        },
    };
}

export function TaskFiles({ files, title, onAttach, onDetach }: Props) {
    const found = useDrive();
    const toast = useToast();
    const [busy, setBusy] = useState<'opening' | 'attaching' | null>(null);
    const [removing, setRemoving] = useState<readonly string[]>([]);
    const [error, setError] = useState<string | null>(null);
    const [said, setSaid] = useState('');
    const open = useRef(true);
    const box = useRef<HTMLElement>(null);

    useEffect(() => {
        open.current = true;
        return () => {
            open.current = false;
        };
    }, []);

    const drive = found?.drive?.ready === true ? found.drive : null;
    const full = files.length >= MAX_FILES;

    function refused(message: string) {
        if (open.current) setError(message);
        else toast.show({ message: `Could not change the files of \u201c${title}\u201d. ${message}` });
    }

    async function attach() {
        if (drive === null || busy !== null) return;
        setBusy('opening');
        setError(null);
        setSaid('');
        try {
            const picked = await pickDriveFile(drive, () => open.current);
            if (picked !== null) {
                setBusy('attaching');
                const known = files.length;
                const result = await onAttach(picked);
                if (!result.ok) refused(result.message);
                else if (open.current) setSaid(known < MAX_FILES ? `${picked.name} attached` : '');
            }
        } catch (problem) {
            refused(problem instanceof PickerProblem ? problem.message : 'Could not open Google Drive. Try again.');
        }
        if (open.current) setBusy(null);
    }

    async function remove(file: TaskFile) {
        setRemoving((now) => [...now, file.id]);
        setError(null);
        const result = await onDetach(file.id);
        if (open.current) {
            setRemoving((now) => now.filter((id) => id !== file.id));
            if (result.ok) {
                setSaid(`${file.name} removed`);
                // The row and its button are gone; the focus stays in the list.
                if (document.activeElement === document.body) box.current?.focus();
            }
        }
        if (!result.ok) refused(result.message);
    }

    const canAttach = drive !== null;
    if (files.length === 0 && !canAttach && found?.failed !== true) return null;

    return (
        <section
            ref={box}
            tabIndex={-1}
            aria-label="Files"
            className="mx-4 mb-8 flex flex-col gap-1 border-t border-hairline pt-4 outline-none focus-visible:outline-2 focus-visible:outline-accent-text sm:mx-8"
        >
            <h3 className="px-2 text-small font-medium text-secondary">Files</h3>
            {files.length === 0 ? null : (
                <ul className="flex flex-col">
                    {files.map((file) => {
                        const link = googleLink(file.link);
                        return (
                            <li key={file.id} className="flex min-h-8 items-center gap-2 rounded-row pl-2 text-ui">
                                <Icon name="file" size={16} className="shrink-0 text-secondary" />
                                {link === null ? (
                                    <span className="min-w-0 flex-1 wrap-anywhere">{file.name}</span>
                                ) : (
                                    <span className="min-w-0 flex-1">
                                        <a
                                            href={link}
                                            target="_blank"
                                            rel="noopener noreferrer"
                                            className="inline-block py-1 underline decoration-hairline underline-offset-2 wrap-anywhere hover:decoration-current focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent-text pointer-coarse:py-3"
                                        >
                                            {file.name}
                                            <span className="sr-only"> (opens in Google Drive)</span>
                                        </a>
                                    </span>
                                )}
                                <button
                                    type="button"
                                    aria-label={`Remove ${file.name}`}
                                    aria-disabled={removing.includes(file.id) || undefined}
                                    onClick={() => {
                                        if (!removing.includes(file.id)) void remove(file);
                                    }}
                                    className="grid size-7 shrink-0 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent-text aria-disabled:opacity-50 pointer-coarse:size-11"
                                >
                                    {removing.includes(file.id) ? <Spinner size={12} /> : <Icon name="x" size={14} />}
                                </button>
                            </li>
                        );
                    })}
                </ul>
            )}
            {canAttach && !full ? (
                <div className="mt-1">
                    <Button variant="text" loading={busy !== null} onClick={() => void attach()}>
                        {busy === null ? <Icon name="plus" size={14} /> : null}
                        {busy === null ? 'Attach from Drive' : busy === 'opening' ? 'Opening Drive' : 'Attaching'}
                    </Button>
                </div>
            ) : null}
            {canAttach && full ? (
                <p className="px-2 text-small text-secondary">A task holds at most {MAX_FILES} files.</p>
            ) : null}
            {found?.failed ? (
                <div className="flex flex-wrap items-center gap-2 px-2">
                    <p className="text-small text-secondary">Could not check Google Drive.</p>
                    <Button variant="text" onClick={found.retry}>
                        Try again
                    </Button>
                </div>
            ) : null}
            {error === null ? null : (
                <p role="alert" className="px-2 text-small text-danger">
                    {error}
                </p>
            )}
            <p role="status" className="sr-only">
                {said}
            </p>
        </section>
    );
}
