// The earlier chats: open one, delete one (asked once, in place) or start a new one (BH-AGT-23).

import { useEffect, useRef, useState } from 'react';
import type { MouseEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Icon } from '@/components/ui/Icon';
import { cx } from '@/components/ui/cx';
import { settledFocus, useSay } from './status';
import type { Chat } from '@/types';

type Props = {
    chats: readonly Chat[];
    openId: string | null;
    onOpen: (id: string) => void;
    onDelete: (id: string) => Promise<void>;
    /** Absent where no chat can be started. */
    onNew?: (() => void) | undefined;
};

const DAY = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short' });

const ROW =
    'flex min-h-8 items-center gap-2 rounded-row px-2 text-left text-ui hover:bg-hover focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text pointer-coarse:min-h-11';

export function ChatList({ chats, openId, onOpen, onDelete, onNew }: Props) {
    const [asking, setAsking] = useState<string | null>(null);
    const [deleting, setDeleting] = useState<string | null>(null);

    const say = useSay();
    const list = useRef<HTMLUListElement>(null);
    const question = useRef<HTMLLIElement>(null);
    const now = useRef(chats);
    useEffect(() => {
        now.current = chats;
    });

    /** The pressed button is replaced by something else: the focus follows it. */
    function ask(event: MouseEvent<HTMLElement>, chat: Chat) {
        setAsking(chat.id);
        settledFocus(
            event.currentTarget,
            () => question.current,
            () => '',
            say,
        );
    }

    function cancel(event: MouseEvent<HTMLElement>) {
        setAsking(null);
        settledFocus(
            event.currentTarget,
            () => list.current,
            () => '',
            say,
        );
    }

    async function remove(event: MouseEvent<HTMLElement>, chat: Chat) {
        const pressed = event.currentTarget;
        setDeleting(chat.id);
        await onDelete(chat.id);
        setDeleting(null);
        setAsking(null);
        settledFocus(
            pressed,
            () => list.current,
            () => (now.current.some(({ id }) => id === chat.id) ? '' : `Chat deleted: ${chat.title}`),
            say,
        );
    }

    return (
        <div className="flex flex-col gap-1">
            {onNew === undefined ? null : (
                <button type="button" onClick={onNew} className={cx(ROW, 'w-full font-medium')}>
                    <Icon name="compose" size={16} className="flex-none text-secondary" />
                    New chat
                </button>
            )}
            {chats.length === 0 ? <p className="px-2 py-1 text-ui text-secondary">No earlier chats.</p> : null}
            <ul
                ref={list}
                tabIndex={-1}
                aria-label="Earlier chats"
                className="flex flex-col gap-0.5 focus-visible:outline-2 focus-visible:outline-accent-text"
            >
                {chats.map((chat) =>
                    asking === chat.id ? (
                        <li
                            key={chat.id}
                            ref={question}
                            tabIndex={-1}
                            className="flex flex-wrap items-center gap-x-2 gap-y-1 rounded-row bg-hover px-2 py-1 focus-visible:outline-2 focus-visible:outline-accent-text"
                        >
                            <p className="min-w-0 flex-1 basis-40 break-words text-ui">
                                Delete &ldquo;{chat.title}&rdquo;? Its tasks and events stay.
                            </p>
                            <div className="flex gap-1">
                                <Button loading={deleting === chat.id} onClick={(event) => void remove(event, chat)}>
                                    Delete
                                </Button>
                                <Button variant="text" disabled={deleting === chat.id} onClick={cancel}>
                                    Cancel
                                </Button>
                            </div>
                        </li>
                    ) : (
                        <li key={chat.id} className="flex items-center gap-1">
                            <button
                                type="button"
                                onClick={() => onOpen(chat.id)}
                                aria-current={chat.id === openId ? 'true' : undefined}
                                className={cx(ROW, 'group min-w-0 flex-1', chat.id === openId && 'bg-selected')}
                            >
                                <span className="min-w-0 flex-1 truncate">{chat.title}</span>
                                <span
                                    className={cx(
                                        'flex-none text-small tabular-nums group-hover:text-text',
                                        chat.id === openId ? 'text-text' : 'text-secondary',
                                    )}
                                >
                                    {DAY.format(new Date(chat.updatedAt))}
                                </span>
                            </button>
                            <button
                                type="button"
                                aria-label={`Delete chat: ${chat.title}`}
                                onClick={(event) => ask(event, chat)}
                                className="grid size-8 flex-none place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text pointer-coarse:size-11"
                            >
                                <Icon name="trash" size={16} />
                            </button>
                        </li>
                    ),
                )}
            </ul>
        </div>
    );
}
