// Each change is sent at once; there is nothing to save.

import { usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { Button, Icon, useToast } from '@/components/ui';
import { Spinner } from '@/components/ui/Spinner';
import type { Outcome } from '@/lib/http';
import type { SharedProps, TaskFile } from '@/types';
import { googleLink } from './api';
import type { NewTaskFile } from './api';
import { PickerProblem, pickDriveFile } from './picker';
import { useConnections } from './useConnections';

/** The most files one task holds (BR-DRV-01). */
const MAX_FILES = 10;

type Props = {
    files: readonly TaskFile[];
    /** The task's title, for a refusal that arrives after the panel has gone. */
    title: string;
    onAttach: (file: NewTaskFile) => Promise<Outcome>;
    onDetach: (fileId: string) => Promise<Outcome>;
};

/** The focus fell to the page (Google's window took it, or its button is gone): it goes to `target`. */
function returnFocus(target: () => HTMLElement | null) {
    setTimeout(() => {
        if (document.activeElement === document.body) target()?.focus();
    }, 0);
}

export function TaskFiles({ files, title, onAttach, onDetach }: Props) {
    // Asked when a task is opened; on Basic nobody is asked.
    const paused = usePage<SharedProps>().props.user?.plan === 'basic';
    const connections = useConnections(!paused);
    const toast = useToast();
    const [busy, setBusy] = useState<'opening' | 'attaching' | null>(null);
    const [removing, setRemoving] = useState<readonly string[]>([]);
    const [error, setError] = useState<string | null>(null);
    const [said, setSaid] = useState('');
    const open = useRef(true);
    const box = useRef<HTMLElement>(null);
    const attachButton = useRef<HTMLButtonElement>(null);

    useEffect(() => {
        open.current = true;
        return () => {
            open.current = false;
        };
    }, []);

    const found = paused ? null : (connections.value?.drive ?? null);
    const drive = found?.ready === true ? found : null;
    const failed = !paused && connections.failure !== null;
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
                const result = await onAttach(picked);
                if (!result.ok) refused(result.message);
                else if (open.current) setSaid(`${picked.name} attached`);
            }
        } catch (problem) {
            refused(problem instanceof PickerProblem ? problem.message : 'Could not open Google Drive. Try again.');
        }
        if (!open.current) return;
        setBusy(null);
        returnFocus(() => attachButton.current ?? box.current);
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
                returnFocus(() => box.current);
            }
        }
        if (!result.ok) refused(result.message);
    }

    const canAttach = drive !== null;
    if (files.length === 0 && !canAttach && !failed) return null;

    return (
        <section
            ref={box}
            tabIndex={-1}
            aria-label="Files"
            className="mx-4 mb-8 flex flex-col gap-1 border-t border-hairline pt-4 focus-visible:outline-2 focus-visible:outline-accent-text sm:mx-8"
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
                    <Button ref={attachButton} variant="text" loading={busy !== null} onClick={() => void attach()}>
                        {busy === null ? <Icon name="plus" size={14} /> : null}
                        {busy === null ? 'Attach from Drive' : busy === 'opening' ? 'Opening Drive' : 'Attaching'}
                    </Button>
                </div>
            ) : null}
            {canAttach && full ? (
                <p className="px-2 text-small text-secondary">A task holds at most {MAX_FILES} files.</p>
            ) : null}
            {failed ? (
                <div className="flex flex-wrap items-center gap-2 px-2">
                    <p className="text-small text-secondary">Could not check Google Drive.</p>
                    <Button variant="text" onClick={connections.retry}>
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
