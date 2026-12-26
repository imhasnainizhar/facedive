import { Link, router, usePage } from '@inertiajs/react';
import { CloseButton, Dialog } from '@/components/ui/Dialog';
import { Icon } from '@/components/ui/Icon';
import type { IconName } from '@/components/ui/Icon';
import { cx } from '@/components/ui/cx';
import type { SharedProps } from '@/types';
import { AccountPane } from './AccountPane';
import { AppearancePane } from './AppearancePane';

export type SettingsSection = 'appearance' | 'account';

// The rest (connections, AI, plan) arrive with their milestones: no dead rows here.
const SECTIONS: readonly { id: SettingsSection; label: string; icon: IconName }[] = [
    { id: 'appearance', label: 'Appearance', icon: 'palette' },
    { id: 'account', label: 'Account', icon: 'user' },
];

/** The section named at the end of the path; anything unknown falls back to Appearance. */
export function sectionOf(url: string): SettingsSection {
    return url.split('?')[0]?.split('/').pop() === 'account' ? 'account' : 'appearance';
}

export function SettingsDialog() {
    const page = usePage<SharedProps>();
    const user = page.props.user;
    const section = sectionOf(page.url);

    if (user === null) return null;

    return (
        <Dialog open onClose={() => router.visit('/calendar')} title="Settings" showTitle={false} size="lg">
            <div className="flex min-h-0 flex-1 flex-col sm:flex-row">
                <nav
                    aria-label="Settings"
                    className="flex flex-none flex-row gap-1 overflow-x-auto bg-sidebar p-2 sm:w-60 sm:flex-col sm:overflow-auto sm:px-2 sm:py-3"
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
                    {SECTIONS.map((item) => (
                        <Link
                            key={item.id}
                            href={`/settings/${item.id}`}
                            preserveState
                            aria-current={item.id === section ? 'page' : undefined}
                            className={cx(
                                'flex h-[30px] flex-none items-center gap-2 whitespace-nowrap rounded-row px-2 text-ui font-medium hover:bg-hover pointer-coarse:min-h-11',
                                'focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text',
                                item.id === section ? 'bg-selected text-text' : 'text-secondary',
                            )}
                        >
                            <Icon name={item.icon} />
                            {item.label}
                        </Link>
                    ))}
                </nav>
                <section
                    aria-labelledby="settings-heading"
                    className="relative min-w-0 flex-1 overflow-y-auto px-4 pb-10 pt-5 sm:px-10 sm:pt-7"
                >
                    <CloseButton onClose={() => router.visit('/calendar')} className="absolute right-3 top-3" />
                    <h2 id="settings-heading" className="text-heading">
                        {section === 'appearance' ? 'Appearance' : 'Account'}
                    </h2>
                    {section === 'appearance' ? <AppearancePane /> : <AccountPane key={user.id} user={user} />}
                </section>
            </div>
        </Dialog>
    );
}
