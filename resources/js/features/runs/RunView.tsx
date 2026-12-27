// An open run: what it is, how it went, and the buttons its state allows.

import { usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Button, Icon, cx, useToast } from '@/components/ui';
import { UNDO_MS } from '@/components/ui/Toast';
import { AnswerText } from '../agent/AnswerText';
import { billingWall, useAsksForKeys, useNeedsPro } from '../billing/access';
import { NeedsPro, PlanNotice, goToPlan } from '../billing/NeedsPro';
import { clock, shortDate } from '../calendar/dates';
import { wallAt } from '../calendar/zone';
import { runsApi } from './api';
import type { Failure, Outcome } from './api';
import { SetUpLink, useRunsOnReturn } from './notReady';
import { PROVIDER_OF, REPEAT_LABEL, actionKey, dollars } from './runForm';
import { sameSession, sessionNow } from './session';
import { POWER_MARK, RUN_STATE, STOP_LATE_MS, isLive, isReady, runWord } from './state';
import { closeRun, openRun, refreshRuns, useRunRevision } from './store';
import type { Run, RunDetail, RunPlan, SharedProps } from '@/types';

type Loaded = { detail: RunDetail | null; plan: RunPlan | null };

function withValue<T, U>(result: Outcome<T>, make: (value: T) => U): Outcome<U> {
    return result.ok ? { ok: true, value: make(result.value) } : result;
}

/** What the open run is made of: a coming one is its plan, one that exists is its stored detail. */
function useLoaded(run: Run): { loaded: Loaded | null; failure: Failure | null; reload: () => void } {
    const [loaded, setLoaded] = useState<Loaded | null>(null);
    const [failure, setFailure] = useState<Failure | null>(null);
    const [again, setAgain] = useState(0);
    const revision = useRunRevision();
    // Refetch when the store hears that the run moved on, not when its object is merely a new copy.
    const change = `${run.state}|${run.stopping}|${run.reason?.code ?? ''}|${revision}|${again}`;

    useEffect(() => {
        let current = true;
        const asking: Promise<Outcome<Loaded>> =
            run.state === 'planned' || run.id === null
                ? runsApi.openPlan(run.planId).then((result) => withValue(result, (plan) => ({ detail: null, plan })))
                : runsApi.openRun(run.id).then((result) => withValue(result, (detail) => ({ detail, plan: null })));
        void asking.then((result) => {
            if (!current) return;
            setFailure(result.ok ? null : result);
            if (result.ok) setLoaded(result.value);
        });
        return () => {
            current = false;
        };
        // `change` stands for the parts of `run` that matter.
    }, [run.id, run.planId, change]);

    return { loaded, failure, reload: () => setAgain((now) => now + 1) };
}

/** Whether a stop asked for at `askedAt` has gone unconfirmed for too long; turns true by itself. */
function useStopLate(askedAt: string | null): boolean {
    const [late, setLate] = useState(false);

    useEffect(() => {
        const wait = askedAt === null ? null : Date.parse(askedAt) + STOP_LATE_MS - Date.now();
        setLate(wait !== null && wait <= 0);
        if (wait === null || wait <= 0) return;
        const timer = setTimeout(() => setLate(true), wait);
        return () => clearTimeout(timer);
    }, [askedAt]);

    return late;
}

/** An address the page may link to: web addresses only. */
function webAddress(address: string | null): string | null {
    if (address === null) return null;
    try {
        const url = new URL(address);
        return url.protocol === 'http:' || url.protocol === 'https:' ? url.href : null;
    } catch {
        return null;
    }
}

function whenOf(startsAt: string, timeZone: string): string {
    const wall = wallAt(Date.parse(startsAt), timeZone);
    return `${shortDate(wall.date)}, ${clock(wall.minute)}`;
}

function Fact({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="flex items-start gap-2 py-1">
            <dt className="w-[112px] shrink-0 px-2 text-ui text-secondary sm:w-[140px]">{label}</dt>
            <dd className="min-w-0 flex-1 break-words px-2 text-ui text-text">{children}</dd>
        </div>
    );
}

type Props = {
    run: Run;
    timeZone: string;
    onEdit: (plan: RunPlan) => void;
};

export function RunView({ run, timeZone, onEdit }: Props) {
    const toast = useToast();
    const { loaded, failure, reload } = useLoaded(run);
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<Failure | null>(null);
    const working = useRef(false);
    const startKey = useRef(actionKey());
    const againKey = useRef(actionKey());
    const view = useRef<HTMLDivElement>(null);
    /** Which cancel is waiting for a yes: without Pro a cancelled run cannot be brought back. */
    const [asking, setAsking] = useState<'day' | 'all' | null>(null);
    const question = useRef<HTMLDivElement>(null);
    const pressed = useRef<Element | null>(null);

    const detail = loaded?.detail ?? null;
    const plan = loaded?.plan ?? null;
    const live = isLive(run.state);
    const own = run.power === 'own_app';
    const { runs } = usePage<SharedProps>().props;
    // Nobody could take another run for the person's own app (BR-CON-24).
    const noApp = own && !isReady(runs, 'own_app');
    const needsPro = useNeedsPro();
    const reasonWall = billingWall(run.reason?.code, 'run');
    const problemWall = billingWall(problem?.code);
    // A refused press says it beside its button; the run's own reason does not say the same above it.
    const saidTwice = problemWall !== null && problemWall.sentence === reasonWall?.sentence;
    const startable = run.state === 'planned';
    const rerunnable =
        run.state === 'done' ||
        run.state === 'failed' ||
        run.state === 'stopped' ||
        (own && run.state === 'handed_over');
    useRunsOnReturn();
    // On the platform the provider's account is Facedive's, so the person has no page there to go to.
    const onOurKeys = !useAsksForKeys() && PROVIDER_OF[run.power] !== null;
    const link = onOurKeys ? null : webAddress(detail?.url ?? null);
    const repeats = plan !== null && plan.repeats !== 'never';
    const model = detail?.model ?? plan?.model ?? null;
    const limit = detail?.spendLimitCents ?? plan?.spendLimitCents ?? null;
    const word = runWord(run);
    const stopLate = useStopLate(run.stopping ? (detail?.stopRequestedAt ?? null) : null);

    // A button can leave the page with the focus on it, once its work has changed the run: the open run takes over.
    useEffect(() => {
        if (pressed.current === null || pressed.current.isConnected) return;
        pressed.current = null;
        if (document.activeElement === document.body) view.current?.focus();
    });

    useEffect(() => {
        if (asking !== null) question.current?.focus();
    }, [asking]);

    async function act<T>(name: string, work: () => Promise<Outcome<T>>, then?: (value: T) => void) {
        if (working.current) return;
        working.current = true;
        pressed.current = document.activeElement;
        setBusy(name);
        setProblem(null);
        const session = sessionNow();
        const result = await work();
        working.current = false;
        // Someone else is signed in now: this reply changes nothing and shows nothing.
        if (!sameSession(session)) return;
        setBusy(null);
        if (!result.ok) return setProblem(result);
        then?.(result.value);
        void refreshRuns();
    }

    function undoable(message: string, undo: () => Promise<Outcome<unknown>>) {
        const session = sessionNow();
        toast.show({
            message,
            durationMs: UNDO_MS,
            action: {
                label: 'Undo',
                onPress: () =>
                    void undo().then((result) => {
                        if (!sameSession(session)) return;
                        if (!result.ok) toast.show({ message: result.message });
                        void refreshRuns();
                    }),
            },
        });
    }

    function stop() {
        const { id } = run;
        if (id !== null) void act('stop', () => runsApi.stopRun(id));
    }

    const runNow = () =>
        void act(
            'start',
            () => runsApi.startPlan(run.planId, startKey.current.current()),
            (started) => {
                startKey.current.spent();
                openRun(started);
            },
        );

    function runAgain() {
        const { id } = run;
        if (id === null) return;
        void act(
            'again',
            () => runsApi.againRun(id, againKey.current.current()),
            (started) => {
                againKey.current.spent();
                openRun(started);
            },
        );
    }

    /** The panel closes and the run's block goes with it, so the focus goes to the calendar itself. */
    function closeCancelled() {
        closeRun();
        setTimeout(() => document.getElementById('calendar-view')?.focus(), 0);
    }

    function cancelled(message: string, restore: () => Promise<Outcome<unknown>>) {
        closeCancelled();
        if (needsPro) toast.show({ message });
        else undoable(message, restore);
    }

    const cancelDay = () => {
        if (run.slotOn === null) return;
        const day = run.slotOn;
        void act(
            'day',
            () => runsApi.cancelDay(run.planId, day),
            () => cancelled(`Run cancelled for ${shortDate(day)}`, () => runsApi.restoreDay(run.planId, day)),
        );
    };

    const cancelAll = () =>
        void act(
            'all',
            () => runsApi.cancelPlan(run.planId),
            () =>
                cancelled(repeats ? 'All coming runs cancelled' : 'Run cancelled', () =>
                    runsApi.restorePlan(run.planId),
                ),
        );

    return (
        <div
            ref={view}
            tabIndex={-1}
            role="group"
            aria-label={`${run.title}, ${word}`}
            className="flex flex-col gap-4 px-4 pb-8 pt-5 focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text sm:px-8"
        >
            <div>
                <h2 className="break-words px-2 text-panel-title text-text max-sm:text-heading">{run.title}</h2>
                <p className="mt-2 flex items-center gap-2 px-2 text-ui text-text">
                    <Icon
                        name={RUN_STATE[run.state].icon}
                        size={16}
                        className={cx(live && 'animate-pulse motion-reduce:animate-none')}
                    />
                    <span>{word}</span>
                </p>
            </div>

            {run.state === 'handed_over' && !own ? (
                <p className="px-2 text-ui text-secondary">
                    Handed over to your Claude app. Facedive cannot see whether it finished.
                </p>
            ) : null}
            {own && run.state === 'handed_over' && detail !== null ? (
                <p className="px-2 text-ui text-secondary">
                    {detail.appGone
                        ? 'Your app took this and is no longer connected, so no result will come.'
                        : 'Your app took this and has not sent a result back. It can still send one, and the run then shows as done.'}
                </p>
            ) : null}
            {own && run.state === 'offered' ? (
                <p className="px-2 text-ui text-secondary">
                    Your app gets this the next time it asks for due work. If none asks within two hours of its time,
                    the run fails.
                </p>
            ) : null}
            {own && run.state === 'running' && !run.stopping ? (
                <p className="px-2 text-ui text-secondary">
                    Your app has this. The result shows here when it sends it.
                </p>
            ) : null}
            {own && isLive(run.state) ? (
                <p className="px-2 text-ui text-secondary">
                    Stop ends this run in Facedive. Facedive cannot stop your app itself.
                </p>
            ) : null}
            {own && run.state === 'stopped' ? (
                <p className="px-2 text-ui text-secondary">
                    Stopped in Facedive. If your app had already started, Facedive could not stop the app itself.
                </p>
            ) : null}
            {stopLate ? (
                <p role="status" className="px-2 text-ui text-secondary">
                    The provider has not confirmed the stop yet, so this run may still be working and costing money.
                    Facedive keeps asking it to stop.
                </p>
            ) : null}
            {run.state === 'waiting' && !run.stopping && detail !== null ? (
                <p className="px-2 text-ui text-secondary">
                    {onOurKeys ? (
                        <>
                            This run is waiting for an answer, which Facedive can&rsquo;t pass on yet. Stop it and start
                            again with a fuller instruction.
                        </>
                    ) : (
                        <>
                            The agent is waiting for an answer that Facedive cannot give.{' '}
                            {link !== null
                                ? `Open the run in ${POWER_MARK[run.power].word} with the link below and answer it there.`
                                : 'Stop this run, put the answer in the instructions, then run it again.'}
                        </>
                    )}
                </p>
            ) : null}
            {saidTwice ? null : reasonWall !== null ? (
                <PlanNotice wall={reasonWall} onPlan={goToPlan} className="rounded-row bg-selected px-3 py-2" />
            ) : run.reason !== null ? (
                <p role="alert" className="rounded-row bg-selected px-3 py-2 text-ui text-danger">
                    {run.reason.message}
                </p>
            ) : null}

            <dl className="flex flex-col">
                <Fact label="When">{whenOf(run.startsAt, timeZone)}</Fact>
                {plan !== null ? <Fact label="Repeat">{REPEAT_LABEL[plan.repeats]}</Fact> : null}
                <Fact label="Who does it">{POWER_MARK[run.power].word}</Fact>
                {model !== null ? <Fact label="Model">{model}</Fact> : null}
                {detail?.costCents !== null && detail?.costCents !== undefined ? (
                    <Fact label="Cost">
                        <span className="tabular-nums">
                            ${dollars(detail.costCents)}
                            {limit === null ? '' : ` of $${dollars(limit)} limit`}
                        </span>
                    </Fact>
                ) : limit !== null ? (
                    <Fact label="Spending limit">
                        <span className="tabular-nums">${dollars(limit)}</span>
                    </Fact>
                ) : null}
            </dl>

            {failure !== null && loaded === null ? (
                <div className="flex flex-col items-start gap-2 px-2">
                    <p role="alert" className="text-ui text-danger">
                        {failure.message}
                    </p>
                    {failure.status === 404 ? null : <Button onClick={reload}>Try again</Button>}
                </div>
            ) : loaded === null ? (
                <p role="status" className="px-2 text-ui text-secondary">
                    Loading
                </p>
            ) : null}

            {loaded !== null ? (
                <section className="flex flex-col gap-1">
                    <h3 className="px-2 text-ui font-medium text-secondary">What to do</h3>
                    <p className="whitespace-pre-wrap break-words px-2 text-ui text-text">
                        {detail?.instructions ?? plan?.instructions ?? ''}
                    </p>
                </section>
            ) : null}

            {detail?.result !== null && detail?.result !== undefined && detail.result.trim() !== '' ? (
                <section className="flex flex-col gap-1">
                    <h3 className="px-2 text-ui font-medium text-secondary">Result</h3>
                    {own ? (
                        // Another program wrote this: shown exactly as it came, with no links or formatting.
                        <p className="whitespace-pre-wrap break-words px-2 text-ui text-text">{detail.result}</p>
                    ) : (
                        <div className="px-2">
                            <AnswerText text={detail.result} />
                        </div>
                    )}
                </section>
            ) : null}

            {link !== null ? (
                <p className="px-2 text-ui">
                    <a
                        href={link}
                        target="_blank"
                        rel="noopener noreferrer"
                        className="text-accent-text underline underline-offset-2 hover:brightness-125 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text"
                    >
                        {run.power === 'openai' ? 'Open in OpenAI' : 'Open in Claude'}
                        <span className="sr-only"> (opens in a new tab)</span>
                    </a>
                </p>
            ) : null}

            {repeats && !needsPro ? (
                <p className="px-2 text-ui text-secondary">An edit holds for every coming run of this one.</p>
            ) : null}

            {problemWall !== null ? (
                <PlanNotice wall={problemWall} onPlan={goToPlan} className="px-2" />
            ) : problem !== null ? (
                <p role="alert" className="px-2 text-ui text-danger">
                    {problem.message}
                </p>
            ) : null}

            {needsPro && (startable || rerunnable) && reasonWall === null ? (
                <NeedsPro feature="runs" onSeePlan={goToPlan} className="px-2" />
            ) : null}

            {noApp && !needsPro && (startable || rerunnable) ? (
                <p className="px-2 text-ui text-secondary">
                    Connect an app first. <SetUpLink href="/settings/apps" label="Settings > Connected apps" />
                </p>
            ) : null}

            <div className="flex flex-wrap gap-2">
                {live && run.id !== null ? (
                    <Button variant="primary" loading={busy === 'stop' || run.stopping} onClick={stop}>
                        {run.stopping ? 'Stopping' : 'Stop'}
                    </Button>
                ) : null}
                {startable && !needsPro ? (
                    <>
                        {noApp ? null : (
                            <Button variant="primary" loading={busy === 'start'} onClick={runNow}>
                                Run now
                            </Button>
                        )}
                        <Button disabled={plan === null} onClick={() => plan !== null && onEdit(plan)}>
                            Edit
                        </Button>
                    </>
                ) : null}
                {rerunnable && !noApp && !needsPro ? (
                    <Button
                        variant={run.state === 'failed' ? 'primary' : 'quiet'}
                        loading={busy === 'again'}
                        onClick={runAgain}
                    >
                        Run again
                    </Button>
                ) : null}
            </div>

            {run.state === 'planned' && asking !== null ? (
                <div
                    ref={question}
                    tabIndex={-1}
                    role="group"
                    aria-label="Cancel for good?"
                    className="flex flex-col items-start gap-2 px-2 focus-visible:outline-2 focus-visible:outline-accent-text"
                >
                    <p className="text-ui text-text">
                        {asking === 'day'
                            ? 'Cancel this day?'
                            : repeats
                              ? 'Cancel all coming runs?'
                              : 'Cancel this run?'}{' '}
                        This cannot be taken back.
                    </p>
                    <div className="flex flex-wrap gap-2">
                        <Button loading={busy === asking} onClick={asking === 'day' ? cancelDay : cancelAll}>
                            {asking === 'day' ? 'Cancel this day' : repeats ? 'Cancel all coming' : 'Cancel run'}
                        </Button>
                        <Button
                            variant="text"
                            disabled={busy === asking}
                            onClick={() => {
                                setAsking(null);
                                view.current?.focus();
                            }}
                        >
                            Keep it
                        </Button>
                    </div>
                </div>
            ) : run.state === 'planned' ? (
                <div className="flex flex-wrap gap-2">
                    {repeats && run.slotOn !== null ? (
                        <Button
                            variant="text"
                            loading={busy === 'day'}
                            onClick={needsPro ? () => setAsking('day') : cancelDay}
                        >
                            Cancel this day
                        </Button>
                    ) : null}
                    <Button
                        variant="text"
                        loading={busy === 'all'}
                        disabled={plan === null}
                        onClick={needsPro ? () => setAsking('all') : cancelAll}
                    >
                        {repeats ? 'Cancel all coming' : 'Cancel run'}
                    </Button>
                </div>
            ) : null}
        </div>
    );
}
