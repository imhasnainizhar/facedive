import { Head, Link, router, usePage } from '@inertiajs/react';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { ReactNode, RefObject } from 'react';
import { Icon, Menu, cx } from '@/components/ui';
import type { IconName } from '@/components/ui';
import { AgentDock } from '@/features/agent/AgentPanel';
import { agentOf } from '@/features/agent/store';
import { useNeedsPro } from '@/features/billing/access';
import { WaitingMark } from '@/features/connect/WaitingMark';
import { useOnlineBeat } from '@/features/memory/online';
import { SettingsDialog } from '@/features/settings/SettingsDialog';
import type { SettingsSection } from '@/features/settings/SettingsDialog';
import type { SharedProps } from '@/types';

export type ShellSection = 'calendar' | 'tasks' | 'memory' | 'settings';

type Props = {
    current: ShellSection;
    title: string;
    /** The page's one header row, with its h1; the menu button stands beside it on phones. */
    header?: ReactNode;
    /** The shell adds no padding; the page sets its own. */
    children: ReactNode;
};

type NavRow = { section: ShellSection; label: string; icon: IconName; href: string };

const PAGE_ROWS: readonly NavRow[] = [
    { section: 'calendar', label: 'Calendar', icon: 'calendar', href: '/calendar' },
    { section: 'tasks', label: 'Tasks', icon: 'check-square', href: '/calendar?view=list' },
];

const ROW_CLASSES = [
    'flex h-8 w-full items-center gap-2.5 rounded-row px-2 text-left text-ui font-medium hover:bg-hover hover:text-text pointer-coarse:min-h-11',
    'focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text',
].join(' ');

function NavLink({ row, current }: { row: NavRow; current: ShellSection }) {
    const selected = row.section === current;

    return (
        <Link
            href={row.href}
            aria-current={selected ? 'page' : undefined}
            className={cx(ROW_CLASSES, selected ? 'bg-selected text-text' : 'text-secondary')}
        >
            <Icon name={row.icon} size={16} />
            {row.label}
        </Link>
    );
}

type SidebarProps = {
    current: ShellSection;
    name: string;
    waiting: number;
    onSettings: () => void;
    /** Null where there is no agent, so no memory either. */
    onAgent: (() => void) | null;
    onMemory: (() => void) | null;
};

function Sidebar({ current, name, waiting, onSettings, onAgent, onMemory }: SidebarProps) {
    return (
        <nav aria-label="Main" className="flex h-full w-full flex-col border-r border-hairline bg-sidebar px-2 py-2.5">
            <div className="mb-3 flex items-center">
                <Menu
                    label={`${name}, account menu`}
                    triggerClassName="max-w-full gap-2 px-1.5 font-semibold"
                    align="start"
                    trigger={
                        <>
                            <span
                                aria-hidden="true"
                                className="grid size-6 shrink-0 place-items-center rounded-full bg-tint-grey text-small font-semibold"
                            >
                                {name.slice(0, 1).toUpperCase()}
                            </span>
                            <span className="truncate">{name}</span>
                            <Icon name="chevron-down" size={14} className="shrink-0 text-secondary" />
                        </>
                    }
                    items={[
                        { label: 'Settings', icon: 'settings', onSelect: onSettings },
                        { label: 'Sign out', icon: 'log-out', onSelect: () => router.post('/logout') },
                    ]}
                />
            </div>
            <ul className="flex flex-col gap-0.5">
                {PAGE_ROWS.map((row) => (
                    <li key={row.section}>
                        <NavLink row={row} current={current} />
                    </li>
                ))}
                {onMemory === null ? null : (
                    <li>
                        <button type="button" onClick={onMemory} className={cx(ROW_CLASSES, 'text-secondary')}>
                            <Icon name="book" size={16} />
                            Memory
                        </button>
                    </li>
                )}
                {onAgent === null ? null : (
                    <li>
                        <button type="button" onClick={onAgent} className={cx(ROW_CLASSES, 'text-secondary')}>
                            <Icon name="sparkles" size={16} />
                            Agent
                        </button>
                    </li>
                )}
            </ul>
            <div className="flex-1" />
            <button
                type="button"
                onClick={onSettings}
                aria-current={current === 'settings' ? 'page' : undefined}
                className={cx(ROW_CLASSES, current === 'settings' ? 'bg-selected text-text' : 'text-secondary')}
            >
                <Icon name="settings" size={16} />
                Settings
                {waiting > 0 ? <WaitingMark count={waiting} /> : null}
            </button>
        </nav>
    );
}

/**
 * A docked agent pads the page's <main> aside (AgentWindow); the header stands outside it, so that the phone's menu
 * button stays usable over a full-screen agent, and has to give way by as much.
 */
function useGivesWayWith(header: RefObject<HTMLElement | null>, main: RefObject<HTMLElement | null>) {
    useLayoutEffect(() => {
        const bar = header.current;
        const page = main.current;
        if (bar === null || page === null) return;
        const follow = () => {
            bar.style.marginRight = page.style.paddingRight;
        };
        follow();
        const watch = new MutationObserver(follow);
        watch.observe(page, { attributeFilter: ['style'] });
        return () => watch.disconnect();
    }, [header, main]);
}

export function AppShell({ current, title, header, children }: Props) {
    const { user, agent, connections } = usePage<SharedProps>().props;
    const needsPro = useNeedsPro();
    const hasAgent = agent !== null || needsPro;
    useOnlineBeat(agent?.learns === true ? (user?.id ?? null) : null);
    const [menuOpen, setMenuOpen] = useState(false);
    const [settings, setSettings] = useState<SettingsSection | null>(null);
    const page = useRef<HTMLElement>(null);
    const sidebar = useRef<HTMLDivElement>(null);
    const menuButton = useRef<HTMLButtonElement>(null);
    const bar = useRef<HTMLElement>(null);
    useGivesWayWith(bar, page);

    useEffect(() => router.on('navigate', () => setMenuOpen(false)), []);
    // While the phone's menu is open, messages stand clear of its foot (components/ui/Toast).
    useEffect(() => {
        if (!menuOpen) return;
        document.documentElement.dataset.sideMenu = 'open';
        return () => {
            delete document.documentElement.dataset.sideMenu;
        };
    }, [menuOpen]);
    useEffect(() => {
        if (!menuOpen) return;
        // Taken first: the menu is on top of the agent's panel, so the panel keeps this Escape.
        const onKey = (event: KeyboardEvent) => {
            if (event.key !== 'Escape') return;
            // A menu inside the sidebar closes first, on its own Escape.
            if (sidebar.current?.querySelector('[role="menu"]') != null) return;
            event.preventDefault();
            setMenuOpen(false);
            menuButton.current?.focus();
        };
        document.addEventListener('keydown', onKey, true);
        return () => document.removeEventListener('keydown', onKey, true);
    }, [menuOpen]);

    // Past the phone width the sidebar is always shown, so a menu left open would only wait for an Escape.
    useEffect(() => {
        const wide = window.matchMedia('(min-width: 768px)');
        const onChange = () => {
            if (wide.matches) setMenuOpen(false);
        };
        wide.addEventListener('change', onChange);
        return () => wide.removeEventListener('change', onChange);
    }, []);

    // The dialog gives the focus back to whatever had it; a row of the phone's menu is hidden by then.
    function leaveMenuForDialog() {
        if (menuOpen) menuButton.current?.focus();
        setMenuOpen(false);
    }

    function openSettings() {
        leaveMenuForDialog();
        // The Settings page is the dialog already; a second one would stack on it.
        if (current !== 'settings') setSettings('appearance');
    }

    function openSection(section: SettingsSection) {
        leaveMenuForDialog();
        if (current !== 'settings') setSettings(section);
        else router.visit(`/settings/${section}`);
    }

    function openAgent() {
        setMenuOpen(false);
        if (user === null) return;
        const { actions } = agentOf(user.id);
        if (needsPro) actions.show();
        else actions.open();
    }

    // A new name or time zone changes what the page behind shows, so its props are asked for again.
    function closeSettings() {
        setSettings(null);
        router.reload();
    }

    return (
        // A phone's header row is taller than the desktop's top bar was; the agent starts under it.
        <div className="flex h-dvh overflow-hidden bg-page text-text max-md:[--topbar-height:56px]">
            <Head title={title} />
            <div
                ref={sidebar}
                className={cx(
                    'z-40 w-[var(--sidebar-width)] shrink-0 max-md:fixed max-md:inset-y-0 max-md:left-0 max-md:shadow-float',
                    menuOpen ? '' : 'max-md:hidden',
                )}
            >
                <Sidebar
                    current={current}
                    name={user?.name ?? 'Your'}
                    waiting={connections?.waiting ?? 0}
                    onSettings={openSettings}
                    onAgent={hasAgent ? openAgent : null}
                    onMemory={hasAgent ? () => openSection('memory') : null}
                />
            </div>
            {menuOpen ? (
                <button
                    type="button"
                    aria-label="Close menu"
                    onClick={() => setMenuOpen(false)}
                    className="fixed inset-0 z-30 bg-black/40 md:hidden"
                />
            ) : null}
            <div className="relative flex min-w-0 flex-1 flex-col">
                {/* While a menu in it is open it stands over the page and the agent. */}
                <header
                    ref={bar}
                    className={cx(
                        '@container shrink-0 has-[[role=menu]]:relative has-[[role=menu]]:z-30',
                        header === undefined ? 'md:hidden' : 'md:border-b md:border-hairline',
                    )}
                >
                    <div className="flex min-h-[var(--topbar-height)] items-center gap-2 px-3 md:min-h-0 md:px-4">
                        <button
                            ref={menuButton}
                            type="button"
                            aria-label="Menu"
                            aria-expanded={menuOpen}
                            onClick={() => setMenuOpen((open) => !open)}
                            className="grid size-8 shrink-0 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text md:hidden pointer-coarse:size-11"
                        >
                            <Icon name="list" size={18} />
                        </button>
                        <div className="min-w-0 flex-1">{header}</div>
                    </div>
                </header>
                <main ref={page} className="min-h-0 flex-1 overflow-y-auto">
                    {children}
                </main>
                {hasAgent ? (
                    <AgentDock
                        ready={agent?.ready === true}
                        onSettings={() => openSection('ai')}
                        onPlan={() => openSection('plan')}
                        behind={page}
                    />
                ) : null}
            </div>
            {settings === null ? null : (
                <SettingsDialog section={settings} onSection={setSettings} onClose={closeSettings} />
            )}
        </div>
    );
}
