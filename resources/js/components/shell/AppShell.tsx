import { Head, Link, router, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Icon, Menu, cx } from '@/components/ui';
import type { IconName } from '@/components/ui';
import { BRAND_NAME } from '@/brand';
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
    icon: IconName;
    /** The shell adds no padding; the page sets its own. */
    children: ReactNode;
};

type NavRow = { section: ShellSection; label: string; icon: IconName; href: string };

const PRIVATE_ROWS: readonly NavRow[] = [
    { section: 'calendar', label: 'Calendar', icon: 'calendar', href: '/calendar' },
    { section: 'tasks', label: 'Tasks', icon: 'check-square', href: '/calendar?view=list' },
];

const ROW_CLASSES = [
    'flex h-[30px] w-full items-center gap-2 rounded-row px-2 text-left text-ui font-medium hover:bg-hover hover:text-text pointer-coarse:min-h-11',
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
            <Icon name={row.icon} size={18} />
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
        <nav aria-label="Main" className="flex h-full w-full flex-col bg-sidebar px-1.5 pb-3 pt-2">
            <div className="mb-1.5 flex h-[34px] items-center">
                <Menu
                    label={`${name}, account menu`}
                    triggerClassName="max-w-full gap-2 px-2 font-semibold"
                    align="start"
                    trigger={
                        <>
                            <span
                                aria-hidden="true"
                                className="grid size-[22px] shrink-0 place-items-center rounded-tag bg-tint-grey text-small font-semibold"
                            >
                                {name.slice(0, 1).toUpperCase()}
                            </span>
                            <span className="truncate">
                                {name}&rsquo;s {BRAND_NAME}
                            </span>
                            <Icon name="chevron-down" size={14} className="shrink-0 text-secondary" />
                        </>
                    }
                    items={[
                        { label: 'Settings', icon: 'settings', onSelect: onSettings },
                        { label: 'Sign out', icon: 'log-out', onSelect: () => router.post('/logout') },
                    ]}
                />
            </div>
            {onAgent === null ? null : (
                <button type="button" onClick={onAgent} className={cx(ROW_CLASSES, 'text-secondary')}>
                    <Icon name="sparkles" size={18} />
                    Agent
                </button>
            )}
            <p className="px-2 pb-1 pt-[18px] text-small font-medium text-secondary">Private</p>
            <ul className="flex flex-col gap-0.5">
                {PRIVATE_ROWS.map((row) => (
                    <li key={row.section}>
                        <NavLink row={row} current={current} />
                    </li>
                ))}
                {onMemory === null ? null : (
                    <li>
                        <button type="button" onClick={onMemory} className={cx(ROW_CLASSES, 'text-secondary')}>
                            <Icon name="book" size={18} />
                            Memory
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
                <Icon name="settings" size={18} />
                Settings
                {waiting > 0 ? <WaitingMark count={waiting} /> : null}
            </button>
        </nav>
    );
}

export function AppShell({ current, title, icon, children }: Props) {
    const { user, agent, connections } = usePage<SharedProps>().props;
    const needsPro = useNeedsPro();
    const hasAgent = agent !== null || needsPro;
    useOnlineBeat(agent?.learns === true ? (user?.id ?? null) : null);
    const [menuOpen, setMenuOpen] = useState(false);
    const [settings, setSettings] = useState<SettingsSection | null>(null);
    const page = useRef<HTMLElement>(null);
    const sidebar = useRef<HTMLDivElement>(null);
    const menuButton = useRef<HTMLButtonElement>(null);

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
        <div className="flex h-dvh overflow-hidden bg-page text-text">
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
                <header className="flex h-[var(--topbar-height)] shrink-0 items-center gap-2 px-3">
                    <button
                        ref={menuButton}
                        type="button"
                        aria-label="Menu"
                        aria-expanded={menuOpen}
                        onClick={() => setMenuOpen((open) => !open)}
                        className="grid size-7 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text md:hidden pointer-coarse:size-11"
                    >
                        <Icon name="list" size={18} />
                    </button>
                    <div className="flex items-center gap-1.5 px-1.5 text-ui">
                        <Icon name={icon} size={16} className="text-secondary" />
                        <span>{title}</span>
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
