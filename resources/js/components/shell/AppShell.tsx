import { Head, Link, router, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import type { ReactNode } from 'react';
import { Icon, Menu, cx } from '@/components/ui';
import type { IconName } from '@/components/ui';
import { BRAND_NAME } from '@/brand';
import type { SharedProps } from '@/types';

export type ShellSection = 'calendar' | 'tasks' | 'memory' | 'settings';

type Props = {
    /** Which sidebar row is selected. */
    current: ShellSection;
    /** The page name in the top bar and the browser tab. */
    title: string;
    /** The icon beside the page name. */
    icon: IconName;
    /** The page itself. The shell adds no padding; the page sets its own. */
    children: ReactNode;
};

type NavRow = { section: ShellSection; label: string; icon: IconName; href: string };

// Rows join this list as their pages are built (Search, Home, Agent and Memory are not built yet).
const PRIVATE_ROWS: readonly NavRow[] = [
    { section: 'calendar', label: 'Calendar', icon: 'calendar', href: '/calendar' },
    { section: 'tasks', label: 'Tasks', icon: 'check-square', href: '/calendar?view=list' },
];
const SETTINGS_ROW: NavRow = { section: 'settings', label: 'Settings', icon: 'settings', href: '/settings/appearance' };

function NavLink({ row, current }: { row: NavRow; current: ShellSection }) {
    const selected = row.section === current;

    return (
        <Link
            href={row.href}
            aria-current={selected ? 'page' : undefined}
            className={cx(
                'flex h-[30px] items-center gap-2 rounded-row px-2 text-ui font-medium hover:bg-hover hover:text-text pointer-coarse:min-h-11',
                'focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text',
                selected ? 'bg-selected text-text' : 'text-secondary',
            )}
        >
            <Icon name={row.icon} size={18} />
            {row.label}
        </Link>
    );
}

function Sidebar({ current, name }: { current: ShellSection; name: string }) {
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
                                className="grid size-[22px] shrink-0 place-items-center rounded-[5px] bg-tint-grey text-[13px] font-semibold leading-[22px]"
                            >
                                {name.slice(0, 1).toUpperCase()}
                            </span>
                            <span className="truncate">
                                {name}&rsquo;s {BRAND_NAME}
                            </span>
                            <Icon name="chevron-down" size={14} className="shrink-0 text-secondary" />
                        </>
                    }
                    items={[{ label: 'Sign out', icon: 'log-out', onSelect: () => router.post('/logout') }]}
                />
            </div>
            <p className="px-2 pb-1 pt-[18px] text-small font-medium text-secondary">Private</p>
            <ul className="flex flex-col gap-0.5">
                {PRIVATE_ROWS.map((row) => (
                    <li key={row.section}>
                        <NavLink row={row} current={current} />
                    </li>
                ))}
            </ul>
            <div className="flex-1" />
            <NavLink row={SETTINGS_ROW} current={current} />
        </nav>
    );
}

/** The frame of every signed-in page: sidebar (a menu on phones), a 44px top bar and the page. */
export function AppShell({ current, title, icon, children }: Props) {
    const { user } = usePage<SharedProps>().props;
    const [menuOpen, setMenuOpen] = useState(false);

    useEffect(() => router.on('navigate', () => setMenuOpen(false)), []);
    useEffect(() => {
        if (!menuOpen) return;
        const onKey = (event: KeyboardEvent) => {
            if (event.key === 'Escape') setMenuOpen(false);
        };
        document.addEventListener('keydown', onKey);
        return () => document.removeEventListener('keydown', onKey);
    }, [menuOpen]);

    return (
        <div className="flex h-dvh overflow-hidden bg-page text-text">
            <Head title={title} />
            <div
                className={cx(
                    'z-40 w-[var(--sidebar-width)] shrink-0 max-md:fixed max-md:inset-y-0 max-md:left-0 max-md:shadow-float',
                    menuOpen ? '' : 'max-md:hidden',
                )}
            >
                <Sidebar current={current} name={user?.name ?? 'Your'} />
            </div>
            {menuOpen ? (
                <button
                    type="button"
                    aria-label="Close menu"
                    onClick={() => setMenuOpen(false)}
                    className="fixed inset-0 z-30 bg-black/40 md:hidden"
                />
            ) : null}
            <div className="flex min-w-0 flex-1 flex-col">
                <header className="flex h-[var(--topbar-height)] shrink-0 items-center gap-2 px-3">
                    <button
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
                <main className="min-h-0 flex-1 overflow-y-auto">{children}</main>
            </div>
        </div>
    );
}
