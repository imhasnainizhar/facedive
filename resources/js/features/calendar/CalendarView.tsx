import { router, usePage } from '@inertiajs/react';
import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import type { KeyboardEvent } from 'react';
import { Button, Icon, Menu, cx, useToast } from '@/components/ui';
import { UNDO_MS } from '@/components/ui/Toast';
import { agentOf } from '@/features/agent/store';
import { TaskFiles } from '@/features/connections/TaskFiles';
import RunPanel from '@/features/runs/RunPanel';
import { closeRun, newRunAt, openRun, useOpenRun, useReported, useRunDays } from '@/features/runs/store';
import { ReportedPanel } from '@/features/runs/ReportedPanel';
import { SuggestionBar } from '@/features/suggestions/SuggestionBar';
import { SuggestionList } from '@/features/suggestions/SuggestionList';
import { SuggestionPanel } from '@/features/suggestions/SuggestionPanel';
import { useWeekSuggestions } from '@/features/suggestions/useWeekSuggestions';
import { PlanWeekButton } from '@/features/suggestions/PlanWeekButton';
import { NeedsPro, goToPlan } from '@/features/billing/NeedsPro';
import { useNeedsPro } from '@/features/billing/access';
import { Dialog } from '@/components/ui/Dialog';
import type { Outcome } from './api';
import { useCalendarData } from './data';
import { useGoogleSync } from './useGoogleSync';
import { useLookAgain } from './useLookAgain';
import { useDropSave } from './useDropSave';
import { addDays, weekDays, weekdayIndex, weekInWords, weekRangeLabel, weekStartOf } from './dates';
import type { IsoDate } from './dates';
import { DayStrip } from './DayStrip';
import { editTarget, newDraft, seenOf } from './form';
import type { Draft, FormValues, PanelTarget } from './form';
import { groupTasks, reportedRows, runRows, suggestedRunMinute } from './groups';
import { ItemPanel } from './ItemPanel';
import { KINDS, runKey } from './kinds';
import type { ItemKind, ItemOf, ItemRef } from './kinds';
import { ListView } from './ListView';
import { buildWeek } from './placement';
import { WeekGrid } from './WeekGrid';
import { wallAt } from './zone';
import type { Wall } from './zone';
import type { CalendarProps, Event, Reported, Run, SharedProps } from '@/types';

export type CalendarMode = 'calendar' | 'list';

const PHONE = '(width < 48rem)';

function watchPhone(changed: () => void) {
    const query = window.matchMedia(PHONE);
    query.addEventListener('change', changed);
    return () => query.removeEventListener('change', changed);
}

function useIsPhone(): boolean {
    return useSyncExternalStore(
        watchPhone,
        () => window.matchMedia(PHONE).matches,
        () => false,
    );
}

function useNow(timeZone: string): Wall | null {
    const [now, setNow] = useState<Wall | null>(null);
    useEffect(() => {
        const tick = () => setNow(wallAt(Date.now(), timeZone));
        tick();
        const timer = window.setInterval(tick, 30_000);
        return () => window.clearInterval(timer);
    }, [timeZone]);
    return now;
}

function IconButton({
    label,
    icon,
    onClick,
}: {
    label: string;
    icon: 'chevron-left' | 'chevron-right';
    onClick: () => void;
}) {
    return (
        <button
            type="button"
            aria-label={label}
            onClick={onClick}
            className="grid size-7 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:size-11"
        >
            <Icon name={icon} size={16} />
        </button>
    );
}

function Tab({
    id,
    label,
    icon,
    on,
    onSelect,
    onKey,
}: {
    id: CalendarMode;
    label: string;
    icon: 'calendar' | 'list';
    on: boolean;
    onSelect: () => void;
    onKey: (event: KeyboardEvent) => void;
}) {
    return (
        <button
            type="button"
            role="tab"
            id={`tab-${id}`}
            aria-selected={on}
            aria-controls="calendar-view"
            tabIndex={on ? 0 : -1}
            onClick={onSelect}
            onKeyDown={onKey}
            className={`flex h-9 items-center gap-1.5 border-b-2 px-2.5 text-ui font-medium hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text pointer-coarse:min-h-11 ${on ? 'border-text text-text' : 'border-transparent text-secondary'}`}
        >
            <Icon name={icon} size={16} />
            {label}
        </button>
    );
}

function WeekButtons({ onToday, onMove }: { onToday: () => void; onMove: (days: -7 | 7) => void }) {
    return (
        <div className="flex shrink-0 items-center gap-1">
            <Button variant="text" onClick={onToday}>
                Today
            </Button>
            <IconButton label="Previous week" icon="chevron-left" onClick={() => onMove(-7)} />
            <IconButton label="Next week" icon="chevron-right" onClick={() => onMove(7)} />
        </div>
    );
}

type Props = CalendarProps & {
    view: CalendarMode;
    timeZone: string;
    /** The signed-in person's id. */
    owner: string;
};

export function CalendarView({ view, timeZone, owner, ...props }: Props) {
    const { weekStart } = props;
    const data = useCalendarData(props, owner);
    const toast = useToast();
    const drop = useDropSave(data, timeZone);
    const now = useNow(timeZone);
    const today = now?.date ?? props.today;
    const phone = useIsPhone();
    const runsOn = usePage<SharedProps>().props.runs !== null;
    const needsPro = useNeedsPro();
    /** The Pro feature a Basic person asked for here. */
    const [wall, setWall] = useState<'agent' | 'runs' | null>(null);
    const runs = useRunDays(owner, runsOn ? { from: weekStart, to: addDays(weekStart, 6) } : null);
    const reported = useReported(owner);
    const openedRun = useOpenRun();
    const agent = usePage<SharedProps>().props.agent;
    const agentOn = agent !== null;
    const weekEnd = addDays(weekStart, 6);
    const calendar = useRef<HTMLDivElement>(null);
    const drafted = useWeekSuggestions({
        owner,
        days: agentOn ? { from: weekStart, to: weekEnd } : null,
        weekStart,
        weekEnd,
        today,
        calendar,
        undoMs: UNDO_MS,
    });
    const { suggestions, opened: suggestion } = drafted;
    const [listing, setListing] = useState(false);
    if (listing && (!phone || suggestions.length === 0)) setListing(false);
    /** The toast that says the server was not reached, so that there is only one. */
    const unreached = useRef<number | null>(null);
    const [openedReport, setOpenedReport] = useState<Reported | null>(null);
    // As the latest poll has it; the copy stands in once it is no longer among the days shown.
    const shownReport = reported.find(({ id }) => id === openedReport?.id) ?? openedReport;
    /** 0 for Monday to 6 for Sunday; null until the person chooses one. */
    const [weekday, setWeekday] = useState<number | null>(null);
    const chosen =
        weekday !== null ? addDays(weekStart, weekday) : weekStartOf(today) === weekStart ? today : weekStart;
    const [opened, setOpened] = useState<Draft | null>(null);
    const [loadingDone, setLoadingDone] = useState(false);
    const draft = opened ?? data.unsaved[0] ?? null;
    const lookAgain = useLookAgain({
        weekStart,
        timeZone,
        events: data.events,
        tasks: data.tasks,
        editing: draft !== null,
        refreshEvents: data.refreshEvents,
        refreshTasks: data.refreshTasks,
        isSaving: data.isSaving,
        isClosed: data.isClosed,
    });
    useGoogleSync(lookAgain, data.isClosed);

    const columns = useMemo(
        () => buildWeek({ weekStart, tasks: data.tasks, events: data.events, runs, reported, suggestions, timeZone }),
        [weekStart, data.tasks, data.events, runs, reported, suggestions, timeZone],
    );
    const listRuns = useMemo(
        () => (runsOn ? runRows(runs, weekDays(weekStart), timeZone) : null),
        [runsOn, runs, weekStart, timeZone],
    );
    const listReported = useMemo(
        () => reportedRows(reported, weekDays(weekStart), timeZone),
        [reported, weekStart, timeZone],
    );
    const groups = useMemo(() => groupTasks(data.listTasks, today), [data.listTasks, today]);

    function visit(next: { week?: IsoDate; view?: CalendarMode }) {
        const week = next.week ?? weekStart;
        const target = next.view ?? view;
        // Changing only the view keeps the week's items; a new week asks the server for it.
        router.get(
            '/calendar',
            { week, view: target },
            {
                preserveState: true,
                preserveScroll: true,
                ...(next.week === undefined ? { only: ['weekStart'] } : {}),
                // Handled here, or Inertia throws it to nobody.
                onNetworkError: () => {
                    offline(next);
                    return false;
                },
            },
        );
    }

    function offline(wanted: { week?: IsoDate; view?: CalendarMode }) {
        if (unreached.current !== null) toast.dismiss(unreached.current);
        unreached.current = toast.show({
            message: 'Could not reach the server, so nothing changed.',
            durationMs: UNDO_MS,
            action: {
                label: 'Try again',
                onPress: () => {
                    // The button goes with its message.
                    calendar.current?.focus();
                    visit(wanted);
                },
            },
        });
    }

    function showWeek(week: IsoDate, day: IsoDate) {
        setWeekday(weekdayIndex(day));
        if (week !== weekStart) visit({ week });
    }

    function close() {
        setOpenedReport(null);
        if (opened !== null) setOpened(null);
        else if (draft !== null) data.dropDraft(draft.key);
    }

    function open(target: PanelTarget) {
        close();
        closeRun();
        drafted.close();
        setOpened(newDraft(target));
    }

    function showRun(run: Run) {
        close();
        drafted.close();
        openRun(run);
    }

    function showReported(schedule: Reported) {
        close();
        closeRun();
        drafted.close();
        setOpenedReport(schedule);
    }

    function openList() {
        close();
        closeRun();
        drafted.close();
        setListing(true);
    }

    function newRun(date: IsoDate) {
        if (needsPro) {
            setWall('runs');
            return;
        }
        close();
        drafted.close();
        newRunAt(date, suggestedRunMinute(date, now));
    }

    function openItem({ kind, id }: ItemRef) {
        if (kind === 'suggestion') {
            close();
            closeRun();
            drafted.open(id);
            return;
        }
        if (kind === 'run') {
            const run = runs.find((each) => runKey(each) === id);
            if (run !== undefined) showRun(run);
            return;
        }
        if (kind === 'reported') {
            const schedule = reported.find((each) => each.id === id);
            if (schedule !== undefined) showReported(schedule);
            return;
        }
        const item = data.find(kind, id);
        if (item !== undefined) open(editTarget(kind, item));
    }

    function report(outcome: Outcome) {
        if (!outcome.ok) toast.show({ message: outcome.message });
    }

    function planWeek() {
        if (needsPro) {
            setWall('agent');
            return;
        }
        const { actions } = agentOf(owner);
        // Without a model the panel says what is missing.
        if (agent?.ready === true) void actions.planWeek(weekStart);
        else actions.open();
    }

    function toggle(id: string) {
        const task = data.find('task', id);
        if (task === undefined) return;
        void data.update('task', id, { status: task.status === 'done' ? 'todo' : 'done' }).then(report);
    }

    function saveItem<K extends ItemKind>(
        kind: K,
        item: ItemOf[K],
        values: FormValues,
        seen: Event | null,
    ): Promise<Outcome> {
        const patch = KINDS[kind].form.patch(item, values, timeZone);
        return data.update(kind, item.id, patch, seen === null ? undefined : seenOf(seen, patch));
    }

    async function submit({ key, kind, target }: Draft, values: FormValues, seen: Event | null): Promise<Outcome> {
        const outcome = await (target.mode === 'edit'
            ? saveItem(target.kind, target.item, values, seen)
            : data.create(kind, key, KINDS[kind].form.fields(values, timeZone)));
        // A draft that was kept after a refusal and is saved now, perhaps with its panel gone, must not come back.
        if (outcome.ok) data.dropDraft(key);
        return outcome;
    }

    function refusedLate(refused: Draft, title: string) {
        toast.show({ message: `Could not save \u201c${title}\u201d. ${refused.refusal ?? ''}` });
        const { target } = refused;
        if (target.mode === 'edit' && data.isGone(target.kind, target.item.id)) return;
        data.keepDraft(refused);
    }

    function remove<K extends ItemKind>(kind: K, item: ItemOf[K]) {
        close();
        const shown = toast.show({
            message: `${KINDS[kind].label} deleted`,
            durationMs: UNDO_MS,
            action: { label: 'Undo', onPress: () => void data.restore(kind, item).then(report) },
        });
        void data.remove(kind, item.id).then((outcome) => {
            if (outcome.ok) return;
            toast.dismiss(shown);
            report(outcome);
        });
    }

    function moreDone() {
        setLoadingDone(true);
        void data.loadMoreDone().then((outcome) => {
            setLoadingDone(false);
            report(outcome);
        });
    }

    function onTabKey(event: KeyboardEvent) {
        if (['ArrowRight', 'ArrowLeft', 'Home', 'End'].includes(event.key)) {
            event.preventDefault();
            visit({ view: view === 'calendar' ? 'list' : 'calendar' });
        }
    }

    const editing = draft?.target.mode === 'edit' ? draft.target : null;
    const live = editing && editTarget(editing.kind, data.find(editing.kind, editing.item.id) ?? editing.item);
    const selected: ItemRef | null =
        suggestion !== null
            ? { kind: 'suggestion', id: suggestion.id }
            : openedReport !== null
              ? { kind: 'reported', id: openedReport.id }
              : openedRun !== null
                ? { kind: 'run', id: runKey(openedRun) }
                : live === null
                  ? null
                  : { kind: live.kind, id: live.item.id };
    const newDate = view === 'calendar' && phone ? chosen : today;

    const weekButtons = (
        <WeekButtons
            onToday={() => showWeek(weekStartOf(today), today)}
            onMove={(days) => showWeek(addDays(weekStart, days), chosen)}
        />
    );

    return (
        <div className="flex h-full min-h-[560px] flex-col px-4 pb-4 pt-2 md:px-12 md:pt-5">
            <Icon
                name={view === 'list' ? 'check-square' : 'calendar'}
                size={40}
                strokeWidth={1.4}
                className="mb-1.5 text-secondary max-md:hidden"
            />
            <h1 className="text-title text-text">{view === 'list' ? 'Tasks' : 'My week'}</h1>

            <div
                className={cx(
                    'mt-2 flex flex-wrap items-center justify-between gap-x-3 gap-y-1 border-b border-hairline md:mt-3.5',
                    view === 'calendar' && 'md:-mx-8 md:px-8',
                )}
            >
                <div role="tablist" aria-label="View" className="flex items-center gap-1">
                    <Tab
                        id="calendar"
                        label="Calendar"
                        icon="calendar"
                        on={view === 'calendar'}
                        onSelect={() => visit({ view: 'calendar' })}
                        onKey={onTabKey}
                    />
                    <Tab
                        id="list"
                        label="List"
                        icon="list"
                        on={view === 'list'}
                        onSelect={() => visit({ view: 'list' })}
                        onKey={onTabKey}
                    />
                </div>
                <div className="flex grow flex-wrap items-center justify-end gap-1 pb-0.5">
                    {view === 'calendar' && !phone ? (
                        <>
                            <span className="whitespace-nowrap px-1.5 text-ui tabular-nums text-secondary">
                                {weekRangeLabel(weekStart)}
                            </span>
                            {weekButtons}
                        </>
                    ) : null}
                    {view === 'calendar' && (agentOn || needsPro) && weekEnd >= today ? (
                        <PlanWeekButton owner={owner} onPlan={planWeek} />
                    ) : null}
                    {runsOn || needsPro ? (
                        <div className="ml-1.5">
                            <Menu
                                label="New"
                                align="end"
                                triggerClassName="bg-accent-fill! px-3! text-white! hover:bg-accent-fill! hover:brightness-110 active:bg-accent-fill! active:brightness-90 aria-expanded:bg-accent-fill!"
                                trigger={
                                    <>
                                        <Icon name="plus" size={14} strokeWidth={2.4} />
                                        New
                                        <Icon name="chevron-down" size={14} />
                                    </>
                                }
                                items={[
                                    {
                                        label: 'Task',
                                        icon: 'check-square',
                                        onSelect: () =>
                                            open({
                                                mode: 'create',
                                                kind: 'task',
                                                seed: { date: newDate, startMinute: null },
                                            }),
                                    },
                                    { label: 'Agent run', icon: 'cpu', onSelect: () => newRun(newDate) },
                                ]}
                            />
                        </div>
                    ) : (
                        <Button
                            variant="primary"
                            className="ml-1.5"
                            onClick={() =>
                                open({ mode: 'create', kind: 'task', seed: { date: newDate, startMinute: null } })
                            }
                        >
                            <Icon name="plus" size={14} strokeWidth={2.4} />
                            New
                        </Button>
                    )}
                </div>
            </div>

            <div
                id="calendar-view"
                ref={calendar}
                tabIndex={-1}
                role="tabpanel"
                aria-labelledby={`tab-${view}`}
                className={cx(
                    'flex min-h-0 flex-1 flex-col focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text',
                    view === 'calendar' && 'md:-mx-8',
                )}
            >
                {view === 'calendar' ? (
                    <>
                        <p className="sr-only" aria-live="polite">
                            Week of {weekInWords(weekStart)}
                        </p>
                        {phone ? (
                            <>
                                <div className="flex items-center justify-between gap-2 py-1">
                                    <span className="text-ui tabular-nums text-secondary">
                                        {weekInWords(weekStart)}
                                    </span>
                                    {weekButtons}
                                </div>
                                <DayStrip
                                    weekStart={weekStart}
                                    today={today}
                                    chosen={chosen}
                                    onChoose={(date) => setWeekday(weekdayIndex(date))}
                                />
                            </>
                        ) : null}
                        <SuggestionBar
                            ids={suggestions.map(({ id }) => id)}
                            busy={drafted.busy.size > 0}
                            failed={drafted.failed}
                            onAccept={drafted.accept}
                            onDismiss={drafted.dismiss}
                            onRetry={drafted.retry}
                            onReview={phone ? openList : null}
                        />
                        <WeekGrid
                            columns={phone ? columns.filter(({ date }) => date === chosen) : columns}
                            maxLanes={phone ? 3 : 2}
                            today={today}
                            now={now}
                            selected={selected}
                            onSlot={(date, minute) =>
                                open({ mode: 'create', kind: 'task', seed: { date, startMinute: minute } })
                            }
                            onOpen={openItem}
                            onToggle={toggle}
                            timeZone={timeZone}
                            find={data.find}
                            onDrop={drop}
                        />
                    </>
                ) : (
                    <div className="min-h-0 flex-1 overflow-y-auto">
                        <ListView
                            groups={groups}
                            runs={listRuns}
                            onOpenRun={showRun}
                            reported={listReported}
                            onOpenReported={showReported}
                            onOpen={(task) => openItem({ kind: 'task', id: task.id })}
                            onToggle={toggle}
                            onAdd={(group) =>
                                open({
                                    mode: 'create',
                                    kind: 'task',
                                    seed: { date: group.seed.dueOn ?? '', startMinute: null },
                                })
                            }
                            onMoreDone={data.moreDone ? moreDone : null}
                            loadingDone={loadingDone}
                        />
                    </div>
                )}
            </div>

            {runsOn ? <RunPanel /> : null}

            <Dialog
                open={wall !== null}
                onClose={() => setWall(null)}
                title={wall === 'agent' ? 'Plan my week' : 'Agent run'}
            >
                <NeedsPro feature={wall ?? 'runs'} onSeePlan={goToPlan} className="px-5 pb-5" />
            </Dialog>

            {listing ? (
                <SuggestionList
                    suggestions={suggestions}
                    busy={drafted.busy}
                    onAccept={drafted.accept}
                    onDismiss={drafted.dismiss}
                    onClose={() => setListing(false)}
                />
            ) : null}

            {suggestion === null ? null : (
                <SuggestionPanel
                    key={suggestion.id}
                    suggestion={suggestion}
                    busy={drafted.busy.has(suggestion.id)}
                    onAccept={() => drafted.accept([suggestion.id])}
                    onDismiss={() => drafted.dismiss([suggestion.id])}
                    onClose={drafted.close}
                />
            )}

            {shownReport === null ? null : (
                <ReportedPanel
                    key={shownReport.id}
                    schedule={shownReport}
                    timeZone={timeZone}
                    onClose={() => setOpenedReport(null)}
                />
            )}

            {draft === null ? null : (
                <ItemPanel
                    key={draft.key}
                    draft={live === null ? draft : { ...draft, target: live }}
                    timeZone={timeZone}
                    today={today}
                    limit={data.limit}
                    onSubmit={submit}
                    onDelete={() => live !== null && remove(live.kind, live.item)}
                    onClose={close}
                    onRefusedLate={refusedLate}
                    below={(seePlan) =>
                        live?.kind === 'task' ? (
                            <TaskFiles
                                key={live.item.id}
                                files={live.item.files}
                                title={live.item.title}
                                onAttach={(file) => data.attach(live.item.id, file)}
                                onDetach={(fileId) => data.detach(live.item.id, fileId)}
                                onPlan={seePlan}
                            />
                        ) : null
                    }
                    onSeePlan={(kept) => {
                        // Kept above the page, so what was typed is there again on the way back.
                        data.keepDraft(kept);
                        goToPlan();
                    }}
                />
            )}
        </div>
    );
}
