import { useRef } from 'react';
import type { Say } from '@/features/agent/status';
import { Button } from '@/components/ui/Button';
import { Confirm, useConfirm } from '@/features/settings/Confirm';

type Props = { busy: boolean; onDelete: () => Promise<void>; say: Say };

export function DeleteAll({ busy, onDelete, say }: Props) {
    const opener = useRef<HTMLButtonElement>(null);
    const { asking, question, ask, keep, close } = useConfirm(() => opener.current, say);

    async function removeAll() {
        await onDelete();
        close();
    }

    if (!asking) {
        return (
            <div className="mt-6">
                <Button ref={opener} onClick={ask}>
                    Delete all memories
                </Button>
            </div>
        );
    }

    return (
        <Confirm
            ref={question}
            label="Delete all memories?"
            question="Delete all preferences, episodes and the hours you were online? This cannot be undone."
            confirmLabel="Delete all"
            keepLabel="Keep them"
            busy={busy}
            onConfirm={() => void removeAll()}
            onKeep={keep}
            className="mt-6"
        />
    );
}
