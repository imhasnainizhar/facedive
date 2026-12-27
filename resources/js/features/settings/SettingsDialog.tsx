import { usePage } from '@inertiajs/react';
import { CloseButton, Dialog } from '@/components/ui/Dialog';
import { Icon } from '@/components/ui/Icon';
import type { IconName } from '@/components/ui/Icon';
import { cx } from '@/components/ui/cx';
import { PlanPane } from '@/features/billing/PlanPane';
import { sectionShown } from '@/features/billing/access';
import type { SharedProps } from '@/types';
import { WaitingMark } from '@/features/connect/WaitingMark';
import { AiPane } from './AiPane';
import { AppsPane } from './AppsPane';
import { RunsPane } from './RunsPane';
import { AccountPane } from './AccountPane';
import { MemoryPane } from './MemoryPane';
import { AppearancePane } from './AppearancePane';
import { ConnectionsPane } from './ConnectionsPane';

export type SettingsSection = 'appearance' | 'account' | 'plan' | 'ai' | 'memory' | 'runs' | 'apps' | 'connections';

const SECTIONS: readonly { id: SettingsSection; label: string; icon: IconName }[] = [
    { id: 'appearance', label: 'Appearance', icon: 'palette' },
    { id: 'account', label: 'Account', icon: 'user' },
    { id: 'plan', label: 'Plan', icon: 'card' },
    { id: 'ai', label: 'AI models', icon: 'cpu' },
    { id: 'memory', label: 'Memory', icon: 'book' },
    { id: 'runs', label: 'Agent runs', icon: 'refresh' },
    { id: 'apps', label: 'Connected apps', icon: 'plug' },
    { id: 'connections', label: 'Connections', icon: 'plug' },
];

const TITLES: Record<SettingsSection, string> = {
    appearance: 'Appearance',
    account: 'Account',
    plan: 'Plan',
    ai: 'AI models',
    memory: 'Memory',
    runs: 'Agent runs',
    apps: 'Connected apps',
    connections: 'Connections',
};

/** The section named at the end of the path; anything unknown falls back to Appearance. */
export function sectionOf(url: string): SettingsSection {
    const last = url.split('?')[0]?.split('/').pop();
    return last === 'account' ||
        last === 'plan' ||
        last === 'ai' ||
        last === 'memory' ||
        last === 'runs' ||
        last === 'apps' ||
        last === 'connections'
        ? last
        : 'appearance';
}

type Props = { section: SettingsSection; onSection: (section: SettingsSection) => void; onClose: () => void };

/** The Appearance and Account panes stay mounted, so a save in flight and an edit survive a switch; the others do not; so a key typed in the AI or runs pane never outlives the section. */
export function SettingsDialog({ section, onSection, onClose }: Props) {
    const { props } = usePage<SharedProps>();
    const { user, connections } = props;
    // Whatever the address says, a section that is not listed is not shown.
    const shown = (item: SettingsSection) => sectionShown(item, props);
    const waiting = connections?.waiting ?? 0;
    const sections = SECTIONS.filter((item) => shown(item.id));
    const current = shown(section) ? section : 'appearance';

    if (user === null) return null;

    return (
        <Dialog open onClose={onClose} title="Settings" showTitle={false} size="lg">
            <div className="flex min-h-0 flex-1 flex-col sm:flex-row">
                <nav
                    aria-label="Settings"
                    className="flex flex-none flex-row flex-wrap gap-1 bg-sidebar p-2 sm:w-60 sm:flex-col sm:flex-nowrap sm:overflow-auto sm:px-2 sm:py-3"
                >
                    <div className="hidden px-2 pb-1.5 pt-1 text-small font-medium text-secondary sm:block">
                        Account
                    </div>
                    <div className="hidden items-center gap-2.5 px-2 pb-3.5 pt-1.5 sm:flex">
                        <span
                            aria-hidden="true"
                            className="grid size-7 flex-none place-items-center rounded-full bg-tint-brown text-ui font-semibold"
                        >
                            {user.name.slice(0, 1).toUpperCase()}
                        </span>
                        <span className="min-w-0">
                            <span className="block truncate text-ui font-medium">{user.name}</span>
                            <span className="block truncate text-small text-secondary">{user.email}</span>
                        </span>
                    </div>
                    {sections.map((item) => (
                        <button
                            key={item.id}
                            type="button"
                            onClick={() => onSection(item.id)}
                            aria-current={item.id === current ? 'page' : undefined}
                            className={cx(
                                'flex h-[30px] flex-none items-center gap-2 whitespace-nowrap rounded-row px-2 text-left text-ui font-medium hover:bg-hover pointer-coarse:min-h-11',
                                'focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text',
                                item.id === current ? 'bg-selected text-text' : 'text-secondary',
                            )}
                        >
                            <Icon name={item.icon} />
                            {item.label}
                            {item.id === 'apps' && waiting > 0 ? <WaitingMark count={waiting} /> : null}
                        </button>
                    ))}
                </nav>
                <section
                    aria-labelledby="settings-heading"
                    className="relative min-w-0 flex-1 overflow-y-auto px-4 pb-10 pt-5 sm:px-10 sm:pt-7"
                >
                    <CloseButton onClose={onClose} className="absolute right-3 top-3" />
                    <h2 id="settings-heading" className="text-heading">
                        {TITLES[current]}
                    </h2>
                    <div hidden={current !== 'appearance'}>
                        <AppearancePane />
                    </div>
                    <div hidden={current !== 'account'}>
                        <AccountPane key={user.id} user={user} />
                    </div>
                    {current === 'plan' ? <PlanPane /> : null}
                    {current === 'ai' ? <AiPane /> : null}
                    {current === 'memory' ? <MemoryPane onPlan={() => onSection('plan')} /> : null}
                    {current === 'runs' ? <RunsPane onSection={onSection} /> : null}
                    {current === 'apps' ? <AppsPane onPlan={() => onSection('plan')} /> : null}
                    {current === 'connections' ? <ConnectionsPane /> : null}
                </section>
            </div>
        </Dialog>
    );
}
