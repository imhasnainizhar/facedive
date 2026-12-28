import { useRef, useState } from 'react';
import { Button } from '@/components/ui/Button';
import { cx } from '@/components/ui/cx';
import { runsApi } from '@/features/runs/api';
import type { Routine } from '@/types';
import { Confirm, useConfirm } from './Confirm';
import { FOCUS_RING } from './kit';

export function RoutineRow({
    routine,
    onRemoved,
    say,
}: {
    routine: Routine;
    onRemoved: (id: string) => void;
    say: (text: string) => void;
}) {
    const [removing, setRemoving] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const row = useRef<HTMLLIElement>(null);
    const opener = useRef<HTMLButtonElement>(null);
    const { asking, question, ask, keep } = useConfirm(() => opener.current, say);

    async function remove() {
        setRemoving(true);
        setError(null);
        const result = await runsApi.removeRoutine(routine.id);
        setRemoving(false);
        if (result.ok) onRemoved(routine.id);
        else setError(result.message);
    }

    return (
        <li ref={row} tabIndex={-1} className={cx('flex flex-col gap-2 py-3', FOCUS_RING)}>
            <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-3">
                <div className="min-w-0 flex-1">
                    <div className="truncate text-ui font-medium">{routine.name}</div>
                    <div className="truncate text-small text-secondary">
                        <span className="sr-only">{`Routine id ${routine.routineId}. Token ends in ${routine.lastFour}.`}</span>
                        <span aria-hidden="true">
                            {routine.routineId} · token ends {routine.lastFour}
                        </span>
                    </div>
                </div>
                {asking ? null : (
                    <Button ref={opener} variant="text" aria-label={`Remove ${routine.name}`} onClick={ask}>
                        Remove
                    </Button>
                )}
            </div>
            {asking ? (
                <Confirm
                    ref={question}
                    label={`Remove ${routine.name}?`}
                    question="Remove this routine? Plans that use it cannot start until you pick another."
                    confirmLabel="Remove routine"
                    busy={removing}
                    onConfirm={() => void remove()}
                    onKeep={keep}
                />
            ) : null}
            {error === null ? null : (
                <p role="alert" className="text-small text-danger">
                    {error}
                </p>
            )}
        </li>
    );
}
