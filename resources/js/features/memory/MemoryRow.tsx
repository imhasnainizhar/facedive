import { MemoryForm } from './MemoryForm';
import type { MemoryFormProps } from './MemoryForm';
import { Button } from '@/components/ui/Button';
import type { Memory } from '@/types';

const dayFormat = (timeZone: string) =>
    new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', year: 'numeric', timeZone });

function origin(memory: Memory, timeZone: string): string {
    const from = memory.source === 'chat' ? 'From a chat' : 'Added or edited by you';
    const when = dayFormat(timeZone).format(new Date(memory.updatedAt));
    const happened =
        memory.happenedOn === null ? '' : `Happens on ${dayFormat('UTC').format(new Date(memory.happenedOn))} · `;
    return `${happened}${from}, ${when}`;
}

type Props = {
    memory: Memory;
    timeZone: string;
    /** Null unless this memory is being edited. */
    form: MemoryFormProps | null;
    deleting: boolean;
    /** Absent where a memory can only be read and deleted. */
    onEdit?: (() => void) | undefined;
    onDelete: () => void;
};

export function MemoryRow({ memory, timeZone, form, deleting, onEdit, onDelete }: Props) {
    return (
        <li className="border-b border-hairline py-3">
            {form === null ? (
                <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                    <div className="min-w-0 flex-1 basis-56">
                        <p className="break-words text-ui">{memory.text}</p>
                        <p className="mt-0.5 text-small text-secondary">{origin(memory, timeZone)}</p>
                    </div>
                    <div className="-ml-3 flex gap-1 sm:ml-0">
                        {onEdit === undefined ? null : (
                            <Button
                                variant="text"
                                data-opens={memory.id}
                                aria-label={`Edit: ${memory.text}`}
                                onClick={onEdit}
                            >
                                Edit
                            </Button>
                        )}
                        <Button
                            variant="text"
                            // Without Edit, this is where the focus goes after the row beside it is deleted.
                            data-opens={onEdit === undefined ? memory.id : undefined}
                            aria-label={`Delete: ${memory.text}`}
                            loading={deleting}
                            onClick={onDelete}
                        >
                            Delete
                        </Button>
                    </div>
                </div>
            ) : (
                <MemoryForm {...form} submitLabel="Save" />
            )}
        </li>
    );
}
