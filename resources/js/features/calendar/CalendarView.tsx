import { router, usePage } from '@inertiajs/react';
import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { cx, useToast } from '@/components/ui';
import { AppShell } from '@/components/shell/AppShell';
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
import { NeedsPro, goToPlan } from '@/features/billing/NeedsPro';
import { useNeedsPro } from '@/features/billing/access';
import { Dialog } from '@/components/ui/Dialog';
import type { Outcome } from './api';
import { CalendarHeader, NewButton, PhoneHeader, PhoneNav, WeekButtons } from './CalendarHeader';
import type { CalendarMode } from './CalendarHeader';
import { useCalendarData } from './data';
import { useGoogleSync } from './useGoogleSync';
import { useLookAgain } from './useLookAgain';
import { useDropSave } from './useDropSave';
import { addDays, shortDate, weekDays, weekdayIndex, weekInWords, weekRangeLabel, weekStartOf } from './dates';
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
import { heldRange } from './select';
import type { Range } from './select';
import { WeekGrid } from './WeekGrid';
import { wallAt } from './zone';
import type { Wall } from './zone';
import type { CalendarProps, Event, Reported, Run, SharedProps } from '@/types';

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
    const [draftAsTyped, setDraftAsTyped] = useState<{ key: string; range: Range | null } | null>(null);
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

    const editing = draft?.target.mode === 'edit' ? draft.target : null;
    const live = editing && editTarget(editing.kind, data.find(editing.kind, editing.item.id) ?? editing.item);
    const seed = draft?.target.mode === 'create' ? draft.target.seed : null;
    // Only a dragged range has a length of its own. It is drawn while its panel is open, and follows it (BH-CAL-17).
    const dragged =
        seed?.durationMinutes === undefined || seed.startMinute === null
            ? null
            : { date: seed.date, startMinute: seed.startMinute, durationMinutes: seed.durationMinutes };
    const selection =
        dragged !== null && draftAsTyped !== null && draftAsTyped.key === draft?.key ? draftAsTyped.range : dragged;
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

    const weekButtons =
        view === 'calendar' ? (
            <WeekButtons
                onToday={() => showWeek(weekStartOf(today), today)}
                onMove={(days) => showWeek(addDays(weekStart, days), chosen)}
            />
        ) : null;
    const newTask = () => open({ mode: 'create', kind: 'task', seed: { date: newDate, startMinute: null } });
    const newButton = <NewButton onTask={newTask} onRun={runsOn || needsPro ? () => newRun(newDate) : null} />;
    const plan = view === 'calendar' && (agentOn || needsPro) && weekEnd >= today ? { owner, onPlan: planWeek } : null;
    const line = view === 'calendar' ? weekRangeLabel(weekStart) : shortDate(today);
    const showView = (next: CalendarMode) => visit({ view: next });

    return (
        <AppShell
            current={view === 'list' ? 'tasks' : 'calendar'}
            title={view === 'list' ? 'Tasks' : 'Calendar'}
            header={
                phone ? (
                    <PhoneHeader view={view} plan={plan} newButton={newButton} />
                ) : (
                    <CalendarHeader
                        view={view}
                        line={line}
                        weekButtons={weekButtons}
                        plan={plan}
                        newButton={newButton}
                        onView={showView}
                    />
                )
            }
        >
            <div className="flex h-full min-h-[480px] flex-col">
                {phone ? <PhoneNav view={view} line={line} weekButtons={weekButtons} onView={showView} /> : null}

                <div
                    id="calendar-view"
                    ref={calendar}
                    tabIndex={-1}
                    role="tabpanel"
                    aria-labelledby={`tab-${view}`}
                    className={cx(
                        'flex min-h-0 flex-1 flex-col focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text',
                        view === 'calendar' && 'max-md:px-3',
                    )}
                >
                    {view === 'calendar' ? (
                        <>
                            <p className="sr-only" aria-live="polite">
                                Week of {weekInWords(weekStart)}
                            </p>
                            {phone ? (
                                <div className="pt-1.5">
                                    <DayStrip
                                        weekStart={weekStart}
                                        today={today}
                                        chosen={chosen}
                                        onChoose={(date) => setWeekday(weekdayIndex(date))}
                                    />
                                </div>
                            ) : null}
                            {/* The bar brings its own wider inset; this lines it up with the header. */}
                            <div className="md:-mx-4">
                                <SuggestionBar
                                    ids={suggestions.map(({ id }) => id)}
                                    busy={drafted.busy.size > 0}
                                    failed={drafted.failed}
                                    onAccept={drafted.accept}
                                    onDismiss={drafted.dismiss}
                                    onRetry={drafted.retry}
                                    onReview={phone ? openList : null}
                                />
                            </div>
                            <WeekGrid
                                columns={phone ? columns.filter(({ date }) => date === chosen) : columns}
                                maxLanes={phone ? 3 : 2}
                                today={today}
                                now={now}
                                selected={selected}
                                onSlot={(date, minute) =>
                                    open({ mode: 'create', kind: 'task', seed: { date, startMinute: minute } })
                                }
                                onSelect={(range) => open({ mode: 'create', kind: 'task', seed: range })}
                                selection={selection}
                                onOpen={openItem}
                                onToggle={toggle}
                                timeZone={timeZone}
                                find={data.find}
                                onDrop={drop}
                            />
                        </>
                    ) : (
                        <div className="min-h-0 flex-1 overflow-y-auto px-3 md:px-4">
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
                        onRange={(range) =>
                            setDraftAsTyped((was) => ({
                                key: draft.key,
                                range: heldRange(was?.key === draft.key ? was.range : dragged, range),
                            }))
                        }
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
        </AppShell>
    );
}
