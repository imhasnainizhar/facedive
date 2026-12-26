// The agent over the calendar and the list (BH-AGT-16 to 25, 27, 34 to 38): its round button and the panel. All state
// and every action is in store.ts; this file only shows it.

import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { KeyboardEvent } from 'react';
import { Icon } from '@/components/ui/Icon';
import { Spinner } from '@/components/ui/Spinner';
import { cx } from '@/components/ui/cx';
import { AgentButton } from './AgentButton';
import { ChatList } from './ChatList';
import { ModelPicker } from './ModelPicker';
import { useModels } from './models';
import { isRunning, useAgent } from './store';
import type { Agent } from './store';
import { TurnView, undoable } from './TurnView';
import type { Turn } from '@/types';

const MAX_LENGTH = 4000;
/** From here the count shows. */
const COUNT_FROM = 3600;

const EXAMPLES = [
    'Find time for my open tasks this week',
    'Move my afternoon meetings to tomorrow',
    'What is on my calendar on Friday?',
];

const ICON_BUTTON =
    'grid size-7 flex-none place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text aria-pressed:bg-selected aria-pressed:text-text pointer-coarse:size-11';

/** What a screen reader hears when an answer is finished: its words and how many changes it made. */
function announcementOf(turn: Turn): string {
    const words = turn.parts
        .flatMap((part) => (part.kind === 'text' ? [part.text] : []))
        .join(' ')
        .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
        .replace(/[*`]/g, '');
    const made = undoable(turn).length;
    const spoken = [
        words,
        made > 0 ? `${made} ${made === 1 ? 'change' : 'changes'} made.` : '',
        turn.notice?.message ?? '',
    ]
        .filter((each) => each !== '')
        .join(' ');
    return spoken === '' ? 'The agent finished.' : spoken;
}

/** Said once when a running answer ends, never while it is being written. */
function useAnnouncement(turns: readonly Turn[]): string {
    const [said, setSaid] = useState('');
    const running = useRef(new Set<string>());

    useEffect(() => {
        for (const turn of turns) {
            if (turn.status === 'running') running.current.add(turn.id);
            else if (running.current.delete(turn.id)) setSaid(announcementOf(turn));
        }
    }, [turns]);

    return said;
}

/** How far the on-screen keyboard covers the bottom of the page, so the input can stay above it. */
function useKeyboardInset(active: boolean): number {
    const [inset, setInset] = useState(0);

    useEffect(() => {
        const viewport = window.visualViewport;
        if (!active || viewport === null) return;
        const measure = () =>
            setInset(Math.max(0, Math.round(window.innerHeight - viewport.height - viewport.offsetTop)));
        measure();
        viewport.addEventListener('resize', measure);
        viewport.addEventListener('scroll', measure);
        return () => {
            viewport.removeEventListener('resize', measure);
            viewport.removeEventListener('scroll', measure);
            setInset(0);
        };
    }, [active]);

    return inset;
}

type ComposerProps = { agent: Agent; inputRef: React.RefObject<HTMLTextAreaElement | null> };

function Composer({ agent, inputRef }: ComposerProps) {
    const models = useModels();
    const composing = useRef(false);
    const running = isRunning(agent.turns);
    const length = agent.draft.trim().length;
    const over = length > MAX_LENGTH;
    const ready = agent.canSend && !over;

    function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
        if (event.key !== 'Enter' || event.shiftKey || composing.current || event.nativeEvent.isComposing) return;
        event.preventDefault();
        if (ready) void agent.send();
    }

    return (
        <form
            onSubmit={(event) => {
                event.preventDefault();
                if (ready) void agent.send();
            }}
            className="mx-2.5 mb-2.5 flex-none rounded-panel border border-field bg-page focus-within:border-accent-text"
        >
            <textarea
                ref={inputRef}
                rows={1}
                aria-label="Message the agent"
                placeholder="Ask the agent"
                autoComplete="off"
                value={agent.draft}
                onChange={(event) => agent.setDraft(event.target.value)}
                onKeyDown={onKeyDown}
                onCompositionStart={() => (composing.current = true)}
                onCompositionEnd={() => (composing.current = false)}
                className="block max-h-32 min-h-10 w-full resize-none rounded-t-panel bg-transparent px-3 py-2 text-ui text-text [field-sizing:content] placeholder:text-secondary focus-visible:outline-none pointer-coarse:min-h-11"
            />
            <div className="flex items-center gap-2 px-1.5 pb-1.5">
                <ModelPicker
                    compact
                    up
                    label="Model"
                    value={agent.model}
                    models={models.models}
                    failed={models.failed}
                    loading={models.loading}
                    onPick={agent.setModel}
                />
                <span className="flex-1" />
                {length >= COUNT_FROM ? (
                    <span
                        className={cx('flex-none text-small tabular-nums', over ? 'text-danger' : 'text-secondary')}
                        aria-label={`${length} of ${MAX_LENGTH} characters`}
                    >
                        {length.toLocaleString('en')} / {MAX_LENGTH.toLocaleString('en')}
                    </span>
                ) : null}
                {running ? (
                    <button
                        type="button"
                        aria-label="Stop"
                        onClick={() => void agent.stop()}
                        className={cx(ICON_BUTTON, 'bg-selected text-text')}
                    >
                        <Icon name="stop" size={14} />
                    </button>
                ) : (
                    <button
                        type="submit"
                        aria-label="Send"
                        aria-disabled={!ready}
                        className={cx(ICON_BUTTON, ready && 'bg-white/[.14] text-text')}
                    >
                        {agent.sending ? <Spinner /> : <Icon name="arrow-up" size={16} />}
                    </button>
                )}
            </div>
        </form>
    );
}

function Empty({ agent, inputRef }: ComposerProps) {
    return (
        <div className="flex flex-col gap-3">
            <p className="text-ui">I can add and move tasks and events, and answer questions about your week.</p>
            <div className="-mx-2 flex flex-col gap-0.5">
                {EXAMPLES.map((example) => (
                    <button
                        key={example}
                        type="button"
                        onClick={() => {
                            agent.setDraft(example);
                            inputRef.current?.focus();
                        }}
                        className="flex min-h-8 w-full items-center rounded-row px-2 py-1 text-left text-ui hover:bg-hover focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text pointer-coarse:min-h-11"
                    >
                        {example}
                    </button>
                ))}
            </div>
        </div>
    );
}

type PanelProps = { agent: Agent; ready: boolean; onSettings: () => void };

function Panel({ agent, ready, onSettings }: PanelProps) {
    const [view, setView] = useState<'chat' | 'chats'>('chat');
    const input = useRef<HTMLTextAreaElement>(null);
    const link = useRef<HTMLAnchorElement>(null);
    const body = useRef<HTMLDivElement>(null);
    const stick = useRef(true);
    const said = useAnnouncement(agent.turns);
    const inset = useKeyboardInset(true);

    // Opening, and coming back to the chat from the list, puts the cursor where the person types.
    useEffect(() => {
        if (view === 'chat') (ready ? input.current : link.current)?.focus();
    }, [ready, view]);

    useLayoutEffect(() => {
        stick.current = true;
    }, [agent.chat?.id, agent.turns.length]);

    useLayoutEffect(() => {
        const element = body.current;
        if (element !== null && stick.current) element.scrollTop = element.scrollHeight;
    }, [agent.turns, view]);

    function onScroll() {
        const element = body.current;
        if (element !== null) stick.current = element.scrollHeight - element.scrollTop - element.clientHeight < 32;
    }

    function onKeyDown(event: KeyboardEvent) {
        if (event.key === 'Escape' && !event.defaultPrevented) {
            // The item panel closes on any Escape nobody has taken; this one is taken.
            event.preventDefault();
            event.stopPropagation();
            agent.close();
        }
    }

    const latest = agent.turns.at(-1);

    return (
        <aside
            aria-label="Agent"
            tabIndex={-1}
            onKeyDown={onKeyDown}
            style={{ '--kb': `${inset}px` } as React.CSSProperties}
            className={cx(
                // Beside the item panel where there is room; elsewhere over it while the person is in this one.
                'absolute bottom-20 right-6 z-20 focus-within:z-40 min-[1100px]:in-data-[item-panel]:right-[444px] flex w-[380px] max-w-[calc(100%-2rem)] flex-col rounded-panel bg-popover text-text shadow-float outline-none',
                'max-h-[min(600px,calc(100%-6rem))]',
                'max-md:inset-x-0 max-md:bottom-[var(--kb)] max-md:top-[var(--topbar-height)] max-md:w-auto max-md:max-w-none max-md:max-h-none max-md:rounded-none',
            )}
        >
            <div className="flex h-11 flex-none items-center gap-1 pl-3.5 pr-2">
                <Icon name="sparkles" size={16} className="flex-none" />
                <h2 className="flex-1 text-ui font-semibold">Agent</h2>
                {ready ? (
                    <>
                        <button
                            type="button"
                            aria-label="New chat"
                            className={ICON_BUTTON}
                            onClick={() => {
                                agent.newChat();
                                setView('chat');
                            }}
                        >
                            <Icon name="compose" size={16} />
                        </button>
                        <button
                            type="button"
                            aria-label="Chats"
                            aria-pressed={view === 'chats'}
                            className={ICON_BUTTON}
                            onClick={() => setView(view === 'chats' ? 'chat' : 'chats')}
                        >
                            <Icon name="history" size={16} />
                        </button>
                    </>
                ) : null}
                <button type="button" aria-label="Close agent" className={ICON_BUTTON} onClick={agent.close}>
                    <Icon name="x" size={16} />
                </button>
            </div>
            <div
                ref={body}
                onScroll={onScroll}
                className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-3.5 pb-3 pt-1"
            >
                {!ready ? (
                    <div className="flex flex-col items-start gap-1">
                        <p className="text-ui">The agent needs a model to talk to: add a key or a local model.</p>
                        <a
                            ref={link}
                            href="/settings/ai"
                            onClick={(event) => {
                                event.preventDefault();
                                onSettings();
                            }}
                            className="-mx-1 inline-flex min-h-7 items-center rounded-row px-1 text-ui text-accent-text underline underline-offset-2 focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-accent-text pointer-coarse:min-h-11"
                        >
                            Settings &gt; AI models
                        </a>
                    </div>
                ) : view === 'chats' ? (
                    <ChatList
                        chats={agent.chats}
                        openId={agent.chat?.id ?? null}
                        onOpen={(id) => {
                            void agent.openChat(id);
                            setView('chat');
                        }}
                        onDelete={agent.deleteChat}
                        onNew={() => {
                            agent.newChat();
                            setView('chat');
                        }}
                    />
                ) : agent.turns.length === 0 ? (
                    <Empty agent={agent} inputRef={input} />
                ) : (
                    agent.turns.map((turn) => (
                        <TurnView key={turn.id} turn={turn} latest={turn.id === latest?.id} agent={agent} />
                    ))
                )}
            </div>
            {ready ? <Composer agent={agent} inputRef={input} /> : null}
            <div role="status" aria-live="polite" className="sr-only">
                {said}
            </div>
        </aside>
    );
}

/** The agent's button and panel for one signed-in page; render it only when the shared prop is not null. */
export function AgentDock({ ready, onSettings }: { ready: boolean; onSettings: () => void }) {
    const agent = useAgent();
    const button = useRef<HTMLButtonElement>(null);
    const wasOpen = useRef(false);

    useEffect(() => {
        if (wasOpen.current && !agent.isOpen) button.current?.focus();
        wasOpen.current = agent.isOpen;
    }, [agent.isOpen]);

    return (
        <>
            <AgentButton ref={button} open={agent.isOpen} onToggle={agent.isOpen ? agent.close : agent.open} />
            {agent.isOpen ? <Panel agent={agent} ready={ready} onSettings={onSettings} /> : null}
        </>
    );
}
