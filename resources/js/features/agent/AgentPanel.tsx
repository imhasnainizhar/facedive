// The agent over the calendar and the list (BH-AGT-16 to 25, 27, 34 to 38): its round button and the panel. All state
// and every action is in store.ts; this file only shows it.

import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { KeyboardEvent, RefObject } from 'react';
import { buttonClasses } from '@/components/ui/Button';
import { Icon } from '@/components/ui/Icon';
import { cx } from '@/components/ui/cx';
import { MoneyLine, useMoneyRefresh } from '@/features/billing/MoneyLine';
import { NeedsPro, PlanNotice } from '@/features/billing/NeedsPro';
import { billingWall, useAsksForKeys, useNeedsPro } from '@/features/billing/access';
import { prefersReducedMotion } from '@/lib/motion';
import { ITEM_PANEL_FLAG, isComposing } from '../calendar/ItemPanel';
import { AgentButton } from './AgentButton';
import { AgentWindow } from './AgentWindow';
import { announcementOf } from './announcement';
import { ChatList } from './ChatList';
import { Composer, ICON_BUTTON } from './Composer';
import { ITEM_PANEL_ATTRIBUTE } from './itemPanelAttribute';
import { isOpening, wasClosed } from './opening';
import { pillOf } from './pill';
import { SayProvider, useStatus } from './status';
import type { Say } from './status';
import { TurnView } from './TurnView';
import type { Agent } from './store';
import { isBusy, useAgent } from './store';
import type { Turn } from '@/types';

const EXAMPLES = [
    'Find time for my open tasks this week',
    'Move my afternoon meetings to tomorrow',
    'What is on my calendar on Friday?',
];

/** Said once when a running answer ends, never while it is being written. */
function useAnnouncement(turns: readonly Turn[], say: Say): void {
    const running = useRef(new Set<string>());

    useEffect(() => {
        for (const turn of turns) {
            if (turn.status === 'running') running.current.add(turn.id);
            else if (running.current.delete(turn.id)) say(announcementOf(turn));
        }
    }, [turns, say]);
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

type EntryProps = { agent: Agent; inputRef: RefObject<HTMLTextAreaElement | null> };

function Empty({ agent, inputRef }: EntryProps) {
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

type NotReadyProps = { onSettings: () => void; linkRef: RefObject<HTMLAnchorElement | null> };

function NotReady({ onSettings, linkRef }: NotReadyProps) {
    // There is nothing for the person to add on the platform.
    const keys = useAsksForKeys();
    return (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 text-center">
            <Icon name="sparkles" size={20} className="text-secondary" />
            <p className="text-ui">
                {keys ? 'The agent needs a model to talk to.' : 'The agent is not available right now.'}
            </p>
            {keys ? (
                <a
                    ref={linkRef}
                    href="/settings/ai"
                    onClick={(event) => {
                        event.preventDefault();
                        onSettings();
                    }}
                    className={buttonClasses({ variant: 'primary' })}
                >
                    Add a model
                </a>
            ) : null}
        </div>
    );
}

type BodyProps = EntryProps & {
    ready: boolean;
    view: 'chat' | 'chats';
    onView: (view: 'chat' | 'chats') => void;
    onSettings: () => void;
    linkRef: RefObject<HTMLAnchorElement | null>;
    onPlan: () => void;
    /** A person whose plan has no agent sends nothing: old chats are read, deleted, and their changes settled. */
    readOnly: boolean;
};

function Body({ agent, ready, view, onView, onSettings, linkRef, inputRef, onPlan, readOnly }: BodyProps) {
    if (!ready && !readOnly) return <NotReady onSettings={onSettings} linkRef={linkRef} />;
    if (view === 'chats') {
        return (
            <ChatList
                chats={agent.chats}
                openId={agent.chat?.id ?? null}
                onOpen={(id) => {
                    void agent.openChat(id);
                    onView('chat');
                }}
                onDelete={agent.deleteChat}
                onNew={
                    readOnly
                        ? undefined
                        : () => {
                              agent.newChat();
                              onView('chat');
                          }
                }
            />
        );
    }
    if (agent.turns.length === 0) return readOnly ? null : <Empty agent={agent} inputRef={inputRef} />;
    const latest = agent.turns.at(-1);
    return agent.turns.map((turn) => (
        <TurnView
            key={turn.id}
            turn={turn}
            latest={turn.id === latest?.id}
            agent={agent}
            onPlan={onPlan}
            readOnly={readOnly}
        />
    ));
}

type PanelProps = {
    agent: Agent;
    ready: boolean;
    onSettings: () => void;
    onPlan: () => void;
    panelRef: RefObject<HTMLElement | null>;
    buttonRef: RefObject<HTMLButtonElement | null>;
    behind: RefObject<HTMLElement | null>;
    /** Closed or shrunk, and only still here while it goes back into its button. */
    leaving: boolean;
};

function Panel({ agent, ready, onSettings, onPlan, panelRef, buttonRef, behind, leaving }: PanelProps) {
    const needsPro = useNeedsPro();
    const seePro = useRef<HTMLButtonElement>(null);
    const [view, setView] = useState<'chat' | 'chats'>(needsPro ? 'chats' : 'chat');
    const oldChats = needsPro && agent.chats.length > 0;
    const chatsButton = useRef<HTMLButtonElement>(null);
    const input = useRef<HTMLTextAreaElement>(null);
    const link = useRef<HTMLAnchorElement>(null);
    const body = useRef<HTMLDivElement>(null);
    const stick = useRef(true);
    const wasList = useRef(false);
    const [said, say] = useStatus();
    const inset = useKeyboardInset(true);
    const opening = useRef(false);
    const left = useRef(false);
    const close = agent.close;
    const wall = billingWall(agent.problemCode);
    // The chat already says the money is gone, with its own button.
    const saidNoMoney =
        agent.problemCode === 'no_money' || (view === 'chat' && agent.turns.at(-1)?.notice?.code === 'no_money');
    useAnnouncement(agent.turns, say);

    // An answer that starts from outside the panel ("Plan my week") is shown, also from the list of chats.
    const [seenRunning, setSeenRunning] = useState(agent.runningId);
    if (seenRunning !== agent.runningId) {
        setSeenRunning(agent.runningId);
        if (agent.runningId !== null) setView('chat');
    }

    // The cursor goes where the person types when they open the panel, not when the next page draws it again.
    useEffect(() => {
        if (leaving) {
            left.current = true;
            return;
        }
        // Opened again before it had gone: that is the person opening it too.
        if (left.current) opening.current = isOpening();
        left.current = false;
        if (!opening.current) return;
        opening.current = false;
        (needsPro ? seePro.current : ready ? input.current : link.current)?.focus({ preventScroll: true });
    }, [ready, needsPro, leaving]);

    useEffect(() => {
        if (view === 'chat' && wasList.current) (needsPro ? chatsButton.current : input.current)?.focus();
        wasList.current = view === 'chats';
    }, [view, needsPro]);

    // The last old chat took the list with it, and the focus that was in it.
    const hadOldChats = useRef(oldChats);
    useEffect(() => {
        const gone = hadOldChats.current && !oldChats;
        hadOldChats.current = oldChats;
        if (!gone || !needsPro) return;
        if ((document.activeElement ?? document.body) === document.body) seePro.current?.focus();
        say('Chat deleted');
    }, [oldChats, needsPro, say]);

    // Escape closes the panel wherever the focus is, unless something on top of it takes the key first.
    useEffect(() => {
        if (leaving) return;
        const besideItemPanel = new WeakSet<Event>();
        // Taken before the item panel's own handler can close it and remove its flag.
        const note = (event: Event) => {
            if (document.documentElement.dataset[ITEM_PANEL_FLAG] !== undefined) besideItemPanel.add(event);
        };
        const onKey = (event: globalThis.KeyboardEvent) => {
            if (event.key !== 'Escape' || event.defaultPrevented || isComposing(event) || besideItemPanel.has(event)) {
                return;
            }
            if (document.querySelector('[aria-modal="true"]') !== null) return;
            close();
        };
        document.addEventListener('keydown', note, true);
        document.addEventListener('keydown', onKey);
        return () => {
            document.removeEventListener('keydown', note, true);
            document.removeEventListener('keydown', onKey);
        };
    }, [close, leaving]);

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
        if (event.key === 'Escape' && !event.defaultPrevented && !isComposing(event.nativeEvent)) {
            // The item panel closes on any Escape nobody has taken; this one is taken.
            event.preventDefault();
            event.stopPropagation();
            close();
        }
    }

    return (
        <SayProvider value={say}>
            <AgentWindow
                panelRef={panelRef}
                buttonRef={buttonRef}
                justOpened={opening}
                leaving={leaving}
                behind={behind}
                onShrink={agent.shrink}
                onClose={close}
                onKeyDown={onKeyDown}
                style={{ '--kb': `${inset}px` } as React.CSSProperties}
                actions={
                    <>
                        {ready ? (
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
                        ) : null}
                        {ready || oldChats ? (
                            <button
                                ref={chatsButton}
                                type="button"
                                aria-label="Chats"
                                aria-pressed={view === 'chats'}
                                className={ICON_BUTTON}
                                onClick={() => setView(view === 'chats' ? 'chat' : 'chats')}
                            >
                                <Icon name="history" size={16} />
                            </button>
                        ) : null}
                    </>
                }
            >
                <div
                    ref={body}
                    onScroll={onScroll}
                    className={cx(
                        'flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-3.5 pb-3 pt-1',
                        needsPro && !oldChats && 'hidden',
                    )}
                >
                    {needsPro && !oldChats ? null : (
                        <Body
                            agent={agent}
                            ready={ready}
                            view={view}
                            onView={setView}
                            onSettings={onSettings}
                            linkRef={link}
                            inputRef={input}
                            onPlan={onPlan}
                            readOnly={needsPro}
                        />
                    )}
                </div>
                {ready && !saidNoMoney ? <MoneyLine onBuy={onPlan} /> : null}
                {agent.problem === null ? null : wall !== null ? (
                    <PlanNotice
                        wall={wall}
                        onPlan={onPlan}
                        className="mx-2.5 mb-2 flex-none rounded-row bg-hover px-2.5 py-2"
                    />
                ) : (
                    <p
                        role="alert"
                        className="mx-2.5 mb-2 flex-none break-words rounded-row bg-hover px-2.5 py-2 text-ui"
                    >
                        {agent.problem}
                    </p>
                )}
                {needsPro ? (
                    <NeedsPro
                        feature="agent"
                        onSeePlan={onPlan}
                        buttonRef={seePro}
                        className="flex-none px-3.5 pb-3 pt-1"
                    />
                ) : null}
                {ready ? <Composer agent={agent} inputRef={input} /> : null}
                <div role="status" aria-live="polite" className="sr-only">
                    {said}
                </div>
            </AgentWindow>
        </SayProvider>
    );
}

/** As long as the window takes to go back into its button (agent.css). */
const EXIT_MS = 340;

/** True while the window is shown, and for as long as it then takes to leave. Showing it again turns it round. */
function useMounted(shown: boolean): boolean {
    const [mounted, setMounted] = useState(shown);
    if (shown && !mounted) setMounted(true);

    useEffect(() => {
        if (shown || !mounted) return;
        const gone = window.setTimeout(() => setMounted(false), prefersReducedMotion() ? 0 : EXIT_MS);
        return () => window.clearTimeout(gone);
    }, [shown, mounted]);

    return mounted;
}

/**
 * What is behind a full-screen panel cannot be reached: inert while the panel covers a phone. Not while an item panel
 * is open: it lies on top and must stay usable.
 */
function useInertBehind(active: boolean, behind: RefObject<HTMLElement | null>): void {
    useEffect(() => {
        const element = behind.current;
        if (!active || element === null) return;
        const phone = window.matchMedia('(max-width: 767.98px)');
        const root = document.documentElement;
        const apply = () => {
            element.inert = phone.matches && root.dataset[ITEM_PANEL_FLAG] === undefined;
        };
        apply();
        phone.addEventListener('change', apply);
        const flag = new MutationObserver(apply);
        flag.observe(root, { attributeFilter: [ITEM_PANEL_ATTRIBUTE] });
        return () => {
            flag.disconnect();
            phone.removeEventListener('change', apply);
            element.inert = false;
        };
    }, [active, behind]);
}

type DockProps = {
    ready: boolean;
    onSettings: () => void;
    onPlan: () => void;
    behind: RefObject<HTMLElement | null>;
};

/** The agent's button and panel for one signed-in page; render it when the shared prop is not null or Pro is needed. */
export function AgentDock({ ready, onSettings, onPlan, behind }: DockProps) {
    const agent = useAgent();
    const needsPro = useNeedsPro();
    useMoneyRefresh(agent.sending || isBusy(agent));
    const button = useRef<HTMLButtonElement>(null);
    const panel = useRef<HTMLElement>(null);
    const shown = agent.isOpen && !agent.shrunk;
    const mounted = useMounted(shown);
    const wasShown = useRef(false);
    useInertBehind(shown, behind);

    useEffect(() => {
        // Only a focus that was in the window comes back to the button; one the person put elsewhere stays.
        const active = document.activeElement ?? document.body;
        if (wasShown.current && !shown && (active === document.body || panel.current?.contains(active))) {
            button.current?.focus();
        }
        wasShown.current = shown;
        if (!shown) wasClosed();
    }, [shown]);

    const show = needsPro ? agent.show : agent.open;
    const pill = agent.isOpen && agent.shrunk ? pillOf(agent) : null;

    return (
        <>
            <AgentButton ref={button} open={shown} pill={pill} onToggle={shown ? agent.close : show} />
            {mounted ? (
                <Panel
                    agent={agent}
                    ready={ready && !needsPro}
                    onSettings={onSettings}
                    onPlan={onPlan}
                    panelRef={panel}
                    buttonRef={button}
                    behind={behind}
                    leaving={!shown}
                />
            ) : null}
        </>
    );
}
