import { usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { CloseButton, Dialog } from '@/components/ui/Dialog';
import { Icon } from '@/components/ui/Icon';
import { cx } from '@/components/ui/cx';
import { PlanPane } from '@/features/billing/PlanPane';
import { sectionShown } from '@/features/billing/access';
import type { SharedProps } from '@/types';
import { AccountPane } from './AccountPane';
import { AiPane } from './AiPane';
import { AppearancePane } from './AppearancePane';
import { AppsPane } from './AppsPane';
import { ConnectionsPane } from './ConnectionsPane';
import { MemoryPane } from './MemoryPane';
import { RunsPane } from './RunsPane';
import { SettingsNav } from './SettingsNav';
import { UnsavedQuestion } from './UnsavedQuestion';
import { FOCUS_RING } from './kit';
import { SECTIONS } from './sections';
import type { SettingsSection } from './sections';
import { LeaveGuard, createLeaveGuard } from './unsaved';

export type { SettingsSection };

type Props = { section: SettingsSection; onSection: (section: SettingsSection) => void; onClose: () => void };

/** The Appearance and Account panes stay mounted, so a save in flight and an edit survive a switch; the others do not; so a key typed in the AI or runs pane never outlives the section. */
export function SettingsDialog({ section, onSection, onClose }: Props) {
    const { props } = usePage<SharedProps>();
    const { user, connections } = props;
    const [listing, setListing] = useState(false);
    const columns = useRef<HTMLDivElement>(null);
    const heading = useRef<HTMLHeadingElement>(null);
    const scroller = useRef<HTMLDivElement>(null);
    const wanted = useRef<SettingsSection | null>(null);
    const [asking, setAsking] = useState(false);
    const shower = useRef<(section: SettingsSection | undefined) => void>(() => {});
    const [guard] = useState(() => createLeaveGuard(setAsking, (section) => shower.current(section)));
    const asker = useRef<Element | null>(null);
    // Whatever the address says, a section that is not listed is not shown.
    const sections = SECTIONS.filter((item) => sectionShown(item.id, props));
    const current = sections.some((item) => item.id === section) ? section : 'appearance';
    const entry = SECTIONS.find((item) => item.id === current);

    useEffect(() => {
        if (scroller.current !== null) scroller.current.scrollTop = 0;
    }, [current]);

    // After a switch or the back step, the control that had the focus may be gone or hidden.
    useEffect(() => {
        const active = document.activeElement;
        const lost = active === document.body || (active instanceof HTMLElement && active.offsetParent === null);
        const arrived = wanted.current === current;
        if (arrived) wanted.current = null;
        if (!lost && !arrived) return;
        const target = listing
            ? columns.current?.querySelector<HTMLElement>('nav [aria-current="page"]')
            : heading.current;
        target?.focus();
    }, [current, listing]);

    useEffect(() => {
        shower.current = (section) => {
            setListing(false);
            if (section === undefined || section === current) return;
            wanted.current = section;
            onSection(section);
        };
    });

    useEffect(() => () => guard.forget(), [guard]);

    if (user === null) return null;

    function remember() {
        if (!asking) asker.current = document.activeElement;
    }

    function keep() {
        guard.keep();
        const back = asker.current;
        // Once what is under the question takes the focus again.
        setTimeout(() => {
            if (back instanceof HTMLElement && back.offsetParent !== null && back !== document.body) back.focus();
            else heading.current?.focus();
        }, 0);
    }

    /** Escape, the backdrop and Close. While the question is up they answer it with "Keep editing". */
    function close() {
        if (asking) return keep();
        remember();
        guard.leave(onClose);
    }

    function go(next: SettingsSection, focusHeading = false) {
        const move = () => {
            if (focusHeading) wanted.current = next;
            setListing(false);
            onSection(next);
        };
        if (next === current) return move();
        remember();
        guard.change(move);
    }

    function jump(next: SettingsSection) {
        const here = next === current && !listing;
        if (here) heading.current?.focus();
        go(next, !here);
    }

    return (
        <Dialog open onClose={close} title="Settings" showTitle={false} size="lg">
            <LeaveGuard value={guard}>
                <div ref={columns} inert={asking} className="flex min-h-0 flex-1 flex-col sm:flex-row">
                    <CloseButton onClose={close} className="absolute right-3 top-3 z-20" />
                    <SettingsNav
                        sections={sections}
                        current={current}
                        waiting={connections?.waiting ?? 0}
                        onChoose={go}
                        onJump={jump}
                        className={listing ? 'flex' : 'hidden sm:flex'}
                    />
                    <section
                        aria-labelledby="settings-heading"
                        className={cx('min-h-0 min-w-0 flex-1 flex-col', listing ? 'hidden sm:flex' : 'flex')}
                    >
                        <header className="flex-none border-b border-hairline px-4 pb-3 pt-3 sm:px-8 sm:pt-6">
                            <button
                                type="button"
                                onClick={() => setListing(true)}
                                className={cx(
                                    '-ml-2 mb-1 inline-flex min-h-11 items-center gap-1 rounded-row px-2 text-ui font-medium text-secondary hover:bg-hover sm:hidden',
                                    FOCUS_RING,
                                )}
                            >
                                <Icon name="chevron-left" size={16} />
                                All settings
                            </button>
                            <h2
                                id="settings-heading"
                                ref={heading}
                                tabIndex={-1}
                                className={cx('rounded-row pr-10 text-heading', FOCUS_RING)}
                            >
                                {entry?.label}
                            </h2>
                            <p className="mt-1 pr-10 text-ui text-secondary">{entry?.line}</p>
                        </header>
                        <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto px-4 pb-10 sm:px-8">
                            <div hidden={current !== 'appearance'}>
                                <AppearancePane />
                            </div>
                            <div hidden={current !== 'account'}>
                                <AccountPane key={user.id} user={user} />
                            </div>
                            {current === 'plan' ? <PlanPane /> : null}
                            {current === 'ai' ? <AiPane /> : null}
                            {current === 'memory' ? <MemoryPane onPlan={() => go('plan')} /> : null}
                            {current === 'runs' ? <RunsPane onSection={go} /> : null}
                            {current === 'apps' ? <AppsPane onPlan={() => go('plan')} /> : null}
                            {current === 'connections' ? <ConnectionsPane onPlan={() => go('plan')} /> : null}
                        </div>
                    </section>
                </div>
            </LeaveGuard>
            {asking ? <UnsavedQuestion onKeep={keep} onDiscard={() => guard.discard()} /> : null}
        </Dialog>
    );
}
