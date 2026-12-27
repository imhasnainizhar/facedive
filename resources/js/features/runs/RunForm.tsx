// Plan a run, or change a planned one: the form inside the run panel.

import { usePage } from '@inertiajs/react';
import { useEffect, useId, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Button, SelectControl, cx, useToast } from '@/components/ui';
import { clock } from '../calendar/dates';
import { isComposing } from '../calendar/ItemPanel';
import { PROVIDER_NAMES } from '../agent/api';
import { ModelPicker } from '../agent/ModelPicker';
import { billingWall, useAsksForKeys } from '../billing/access';
import { PlanNotice, goToPlan } from '../billing/NeedsPro';
import { useModels } from '../agent/models';
import { POWERS, REPEATS, mayBeStored, runsApi } from './api';
import { SetUpLink, useRunsOnReturn } from './notReady';
import { sameSession, sessionNow } from './session';
import { isReady } from './state';
import { refreshRuns } from './store';
import {
    COUNTER_FROM,
    INSTRUCTIONS_MAX,
    PROVIDER_OF,
    REPEAT_LABEL,
    actionKey,
    chosenPower,
    emptyValues,
    forgetForm,
    keepForm,
    lengthOf,
    peekForm,
    savePlan,
    serverErrors,
    settleKept,
    valuesOfPlan,
} from './runForm';
import type { RunErrors, RunValues, Target } from './runForm';
import type { Model, Power, RunPlan, SharedProps } from '@/types';

type Props = {
    target: Target;
    /** The day and minute a new run starts at, until the person changes them. */
    seed: { date: string; minute: number };
    timeZone: string;
    onSaved: (plan: RunPlan) => void;
};

type PowerCopy = { name: string; line: string; needs: string; where?: { href: string; label: string } };

const POWER_COPY: Record<Power, PowerCopy> = {
    claude: {
        name: 'Claude',
        line: 'Runs on Claude with your Anthropic key. Your Anthropic account pays for it.',
        needs: 'Needs an Anthropic key.',
        where: { href: '/settings/ai', label: 'Settings > AI models' },
    },
    openai: {
        name: 'ChatGPT (OpenAI)',
        line: 'Runs on OpenAI with your OpenAI key. Your OpenAI account pays for it.',
        needs: 'Needs an OpenAI key.',
        where: { href: '/settings/ai', label: 'Settings > AI models' },
    },
    claude_app: {
        name: 'My Claude app',
        line: 'Starts a routine you made in your own Claude app. It uses your Claude plan, and Facedive cannot see when it finishes.',
        needs: 'Needs a routine from your Claude app.',
        where: { href: '/settings/runs', label: 'Settings > Agent runs' },
    },
    own_app: {
        name: 'In my own app',
        line: 'Waits until your app asks Facedive for due work. The app does it on your own plan and sends the result back.',
        needs: 'Needs a connected app.',
        where: { href: '/settings/apps', label: 'Settings > Connected apps' },
    },
};

/** On the platform these two run on Facedive's keys: there is no key to add and no other account that pays. */
const PLATFORM_COPY: Partial<Record<Power, PowerCopy>> = {
    claude: {
        name: 'Claude',
        line: 'Runs on Claude and counts toward your AI usage.',
        needs: 'Not available right now.',
    },
    openai: {
        name: 'ChatGPT (OpenAI)',
        line: 'Runs on OpenAI and counts toward your AI usage.',
        needs: 'Not available right now.',
    },
};

const START_MINUTES = Array.from({ length: 96 }, (_, index) => index * 15);

const VALUE_CLASSES =
    'h-[34px] w-full min-w-0 rounded-row border-0 bg-transparent px-2 text-ui text-text hover:bg-hover focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-accent-text disabled:cursor-not-allowed disabled:opacity-60 pointer-coarse:h-11 [color-scheme:dark] tabular-nums aria-invalid:outline-2 aria-invalid:outline-danger-line';

function Row({
    label,
    error,
    children,
}: {
    label: string;
    error?: string | undefined;
    children: (ids: { id: string; describedBy: string | undefined; invalid: true | undefined }) => ReactNode;
}) {
    const id = useId();
    const errorId = `${id}-error`;

    return (
        <div className="flex items-start">
            <label
                htmlFor={id}
                className="flex h-[34px] w-[112px] shrink-0 items-center text-ui text-secondary sm:w-[140px] pointer-coarse:h-11"
            >
                {label}
            </label>
            <div className="min-w-0 flex-1">
                {children({ id, describedBy: error ? errorId : undefined, invalid: error ? true : undefined })}
                {error ? (
                    <p id={errorId} className="px-2 pb-1 text-small text-danger">
                        {error}
                    </p>
                ) : null}
            </div>
        </div>
    );
}

/** The form. One that was left with a save in doubt first asks what became of it, and opens empty when it was stored. */
export function RunForm(props: Props) {
    const toast = useToast();
    const [asking, setAsking] = useState(() => props.target.mode === 'create' && peekForm(props.target) !== undefined);
    const [failure, setFailure] = useState<string | null>(null);

    useEffect(() => {
        if (!asking || failure !== null) return;
        let current = true;
        void settleKept(runsApi).then((settled) => {
            if (!current) return;
            if (!settled.ok) return setFailure(settled.message);
            if (settled.value !== null)
                toast.show({ message: `\u201c${settled.value.title}\u201d was saved after all.` });
            setAsking(false);
        });
        return () => {
            current = false;
        };
    }, [asking, failure, toast]);

    if (!asking) return <RunFields {...props} />;
    return failure === null ? (
        <p role="status" className="px-6 pt-5 text-ui text-secondary sm:px-10">
            Loading
        </p>
    ) : (
        <div className="flex flex-col items-start gap-2 px-6 pt-5 sm:px-10">
            <p role="alert" className="text-ui text-danger">
                Could not check whether your last run was saved. {failure} What you typed is kept.
            </p>
            <Button onClick={() => setFailure(null)}>Try again</Button>
        </div>
    );
}

function RunFields({ target, seed, timeZone, onSaved }: Props) {
    const creating = target.mode === 'create';
    const { runs, money } = usePage<SharedProps>().props;
    const toast = useToast();
    const keys = useAsksForKeys();
    const models = useModels();
    const [restored] = useState(() => peekForm(target));
    const [values, setValues] = useState<RunValues>(() => {
        if (restored !== undefined) return restored.values;
        if (target.mode === 'edit') return valuesOfPlan(target.plan);
        return emptyValues(seed, POWERS.find((each) => isReady(runs, each)) ?? 'claude');
    });
    const [errors, setErrors] = useState<RunErrors>({});
    const [refusal, setRefusal] = useState<{ message: string; code: string | null } | null>(null);
    const [pending, setPending] = useState(false);
    const key = useRef(restored?.key ?? actionKey());
    const sending = useRef(false);
    const open = useRef(true);
    const titleBox = useRef<HTMLTextAreaElement>(null);
    const instructionsBox = useRef<HTMLTextAreaElement>(null);
    const titleId = useId();
    const instructionsId = useId();
    const countId = `${instructionsId}-count`;
    const powerLegend = useId();

    const titleError = errors.title;
    const instructionsError = errors.instructions;
    const power = chosenPower(values.power, runs, target);
    const provider = power === null ? null : PROVIDER_OF[power];
    const ready = (id: Power) => isReady(runs, id);
    const routines = runs?.routines ?? [];
    const words = lengthOf(values.instructions);
    const repeating = !creating && target.plan.repeats !== 'never';

    // What the form was opened for; the caller's `target` is a new object on every render.
    const [opened] = useState(target);
    useEffect(() => {
        open.current = true;
        // What was kept is on the screen now; it is kept again only if this one is left unsent.
        forgetForm(opened);
        titleBox.current?.focus();
        return () => {
            open.current = false;
        };
    }, [opened]);

    useRunsOnReturn();

    function change(patch: Partial<RunValues>) {
        setValues((now) => ({ ...now, ...patch }));
    }

    function choosePower(next: Power) {
        if (next === power) return;
        change({ power: next, model: PROVIDER_OF[next] === PROVIDER_OF[values.power] ? values.model : '' });
        setErrors((now) => ({ ...now, power: undefined, model: undefined, routineId: undefined, spend: undefined }));
    }

    function pickModel(model: Model) {
        if (provider !== null && model.provider !== provider) {
            setErrors((now) => ({ ...now, model: `Choose a model from ${PROVIDER_NAMES[provider]}.` }));
            return;
        }
        setErrors((now) => ({ ...now, model: undefined }));
        change({ model: model.id });
    }

    function focusFirst(found: RunErrors) {
        if (found.title !== undefined) titleBox.current?.focus();
        else if (found.instructions !== undefined) instructionsBox.current?.focus();
        else document.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
    }

    async function submit() {
        if (sending.current) return;
        sending.current = true;
        setPending(true);
        setRefusal(null);
        const sent = values;
        const session = sessionNow();
        const saved = await savePlan(runsApi, target, sent, key.current.current(), {
            now: Date.now(),
            timeZone,
            retry: key.current.unsure(),
            unchosen: power === null,
        });
        // Someone else is signed in now: this reply changes nothing and shows nothing.
        if (!sameSession(session)) return;
        const settle = () => {
            sending.current = false;
            setPending(false);
        };
        if (saved.kind === 'invalid') {
            settle();
            setErrors(saved.errors);
            focusFirst(saved.errors);
            return;
        }
        if (saved.kind === 'unchanged') {
            settle();
            if (target.mode === 'edit') onSaved(target.plan);
            return;
        }
        const { outcome } = saved;
        if (outcome.ok) {
            key.current.spent();
            forgetForm(target);
            void refreshRuns();
            onSaved(outcome.value);
            return;
        }
        // A reply that may have been lost keeps its key, and the same press again is the same request.
        key.current.answered(mayBeStored(outcome));
        // The panel was closed while this was on its way: what was typed is kept for the next time it opens.
        if (!open.current) {
            keepForm(target, { values: sent, key: key.current }, session);
            toast.show({ message: `Could not save \u201c${sent.title.trim()}\u201d. ${outcome.message}` });
            return;
        }
        settle();
        setErrors(serverErrors(outcome));
        setRefusal({
            message: mayBeStored(outcome) ? `${outcome.message} What you typed is kept.` : outcome.message,
            code: outcome.code,
        });
    }

    const wall = billingWall(refusal?.code);

    /** What was typed comes back when the form is opened again. */
    function seePlan() {
        keepForm(target, { values, key: key.current }, sessionNow());
        goToPlan();
    }

    return (
        <form
            noValidate
            onSubmit={(event) => {
                event.preventDefault();
                void submit();
            }}
            className="flex flex-col gap-0.5 px-4 pb-8 pt-5 sm:px-8"
        >
            <label htmlFor={titleId} className="sr-only">
                Title
            </label>
            <textarea
                ref={titleBox}
                id={titleId}
                rows={1}
                value={values.title}
                placeholder="Name this run"
                aria-invalid={titleError ? true : undefined}
                aria-describedby={titleError ? `${titleId}-error` : undefined}
                onChange={(event) => change({ title: event.target.value.replace(/\n/g, ' ') })}
                onKeyDown={(event) => {
                    if (event.key === 'Enter' && !event.shiftKey && !isComposing(event.nativeEvent)) {
                        event.preventDefault();
                        void submit();
                    }
                }}
                className="mb-2 block min-h-11 w-full resize-none rounded-row border-0 bg-transparent px-2 text-panel-title text-text [field-sizing:content] placeholder:text-faint focus-visible:outline-none focus-visible:shadow-[inset_0_-2px_0_var(--accent-text)] max-sm:py-[9px] max-sm:text-heading"
            />
            {titleError ? (
                <p id={`${titleId}-error`} className="mb-2 px-2 text-small text-danger">
                    {titleError}
                </p>
            ) : null}

            <label htmlFor={instructionsId} className="px-2 pt-2 text-ui text-secondary">
                What to do
            </label>
            <textarea
                ref={instructionsBox}
                id={instructionsId}
                rows={7}
                value={values.instructions}
                placeholder="Describe the work in your own words"
                aria-invalid={instructionsError ? true : undefined}
                aria-describedby={
                    cx(instructionsError ? `${instructionsId}-error` : '', words >= COUNTER_FROM ? countId : '') ||
                    undefined
                }
                onChange={(event) => change({ instructions: event.target.value })}
                className="mt-1 block max-h-[50vh] min-h-32 w-full resize-y rounded-row border border-field bg-page px-3 py-2 text-ui text-text placeholder:text-secondary hover:border-white/[.55] focus-visible:border-accent-text focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-accent-text aria-invalid:border-danger-line [field-sizing:content]"
            />
            <div className="flex justify-between gap-2 px-2 pt-1">
                {instructionsError ? (
                    <p id={`${instructionsId}-error`} className="text-small text-danger">
                        {instructionsError}
                    </p>
                ) : (
                    <span />
                )}
                {words >= COUNTER_FROM ? (
                    <p
                        id={countId}
                        className={cx(
                            'text-small tabular-nums',
                            words > INSTRUCTIONS_MAX ? 'text-danger' : 'text-secondary',
                        )}
                    >
                        {words.toLocaleString('en-US')} of {INSTRUCTIONS_MAX.toLocaleString('en-US')}
                    </p>
                ) : null}
            </div>

            <fieldset className="mt-4 min-w-0 border-0 p-0">
                <legend className="px-2 pb-1 text-ui text-secondary">Who does it</legend>
                <div className="flex flex-col gap-1">
                    {POWERS.map((each) => {
                        const copy = (keys ? undefined : PLATFORM_COPY[each]) ?? POWER_COPY[each];
                        const inputId = `${powerLegend}-${each}`;
                        return (
                            <div
                                key={each}
                                className={cx(
                                    'flex items-start gap-3 rounded-row px-2 py-2 hover:bg-hover pointer-coarse:py-3',
                                    power === each && 'bg-selected',
                                )}
                            >
                                <input
                                    id={inputId}
                                    type="radio"
                                    name={powerLegend}
                                    checked={power === each}
                                    disabled={!ready(each)}
                                    onChange={() => choosePower(each)}
                                    className="mt-1 size-4 shrink-0 accent-accent-fill focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:size-5"
                                />
                                <div className="min-w-0 flex-1">
                                    <label htmlFor={inputId} className="block text-ui font-medium text-text">
                                        {copy.name}
                                    </label>
                                    {/* The secondary grey is under 4.5:1 on the chosen row's fill (NF-CAL-07). */}
                                    <p className={cx('text-small', power === each ? 'text-text' : 'text-secondary')}>
                                        {copy.line}
                                    </p>
                                    {ready(each) ? null : (
                                        <p
                                            className={cx(
                                                'mt-1 text-small',
                                                power === each ? 'text-text' : 'text-secondary',
                                            )}
                                        >
                                            {copy.needs}{' '}
                                            {copy.where === undefined ? null : (
                                                <SetUpLink
                                                    {...copy.where}
                                                    // The accent is under 4.5:1 on the chosen row's fill too.
                                                    className={power === each ? 'text-text!' : undefined}
                                                />
                                            )}
                                        </p>
                                    )}
                                </div>
                            </div>
                        );
                    })}
                </div>
                {errors.power !== undefined && power === null ? (
                    <p role="alert" className="px-2 pt-1 text-small text-danger">
                        {errors.power}
                    </p>
                ) : null}
            </fieldset>

            <div className="mt-3 flex flex-col gap-0.5">
                {provider !== null ? (
                    <>
                        <Row label="Model" error={errors.model}>
                            {() => (
                                <div className="px-2 pt-[3px] pointer-coarse:pt-0">
                                    <ModelPicker
                                        label={`${PROVIDER_NAMES[provider]} model`}
                                        value={
                                            values.model === '' ? null : modelOf(values.model, provider, models.models)
                                        }
                                        models={models.models.filter((model) => model.provider === provider)}
                                        failed={models.failed.filter((failed) => failed.provider === provider)}
                                        loading={models.loading}
                                        unreachable={models.unreachable}
                                        onRetry={() => void models.reload()}
                                        onPick={pickModel}
                                    />
                                </div>
                            )}
                        </Row>
                        <Row label="Spending limit" error={errors.spend}>
                            {({ id, describedBy, invalid }) => (
                                <div className="flex items-center">
                                    <span aria-hidden="true" className="pl-2 text-ui text-secondary">
                                        $
                                    </span>
                                    <input
                                        id={id}
                                        type="text"
                                        inputMode="decimal"
                                        autoComplete="off"
                                        value={values.spendDollars}
                                        aria-invalid={invalid}
                                        aria-describedby={describedBy}
                                        onChange={(event) => change({ spendDollars: event.target.value })}
                                        className={cx(VALUE_CLASSES, 'max-w-24')}
                                    />
                                </div>
                            )}
                        </Row>
                    </>
                ) : power === 'claude_app' ? (
                    <Row label="Routine" error={errors.routineId}>
                        {({ id, describedBy, invalid }) => (
                            <SelectControl
                                id={id}
                                aria-invalid={invalid}
                                aria-describedby={describedBy}
                                value={values.routineId}
                                options={[
                                    {
                                        value: '',
                                        label: routines.length === 0 ? 'No routines yet' : 'Choose a routine',
                                    },
                                    ...routines.map((routine) => ({ value: routine.id, label: routine.name })),
                                ]}
                                onChange={(event) => change({ routineId: event.target.value })}
                                className={VALUE_CLASSES}
                            />
                        )}
                    </Row>
                ) : null}

                <Row label={values.repeats === 'never' ? 'Day' : 'Starts on'} error={errors.date}>
                    {({ id, describedBy, invalid }) => (
                        <input
                            id={id}
                            type="date"
                            value={values.date}
                            aria-invalid={invalid}
                            aria-describedby={describedBy}
                            onChange={(event) => change({ date: event.target.value })}
                            className={cx(VALUE_CLASSES, '[&::-webkit-calendar-picker-indicator]:opacity-60')}
                        />
                    )}
                </Row>
                <Row label="Time" error={errors.time}>
                    {({ id, describedBy, invalid }) => (
                        <SelectControl
                            id={id}
                            aria-invalid={invalid}
                            aria-describedby={describedBy}
                            value={String(values.startMinute)}
                            options={(START_MINUTES.includes(values.startMinute)
                                ? START_MINUTES
                                : [...START_MINUTES, values.startMinute].sort((a, b) => a - b)
                            ).map((minute) => ({ value: String(minute), label: clock(minute) }))}
                            onChange={(event) => change({ startMinute: Number(event.target.value) })}
                            className={VALUE_CLASSES}
                        />
                    )}
                </Row>
                <Row label="Repeat">
                    {({ id }) => (
                        <SelectControl
                            id={id}
                            value={values.repeats}
                            options={REPEATS.map((each) => ({ value: each, label: REPEAT_LABEL[each] }))}
                            onChange={(event) => {
                                const next = REPEATS.find((each) => each === event.target.value);
                                if (next !== undefined) change({ repeats: next });
                            }}
                            className={VALUE_CLASSES}
                        />
                    )}
                </Row>
            </div>

            {repeating ? (
                <p className="mt-4 px-2 text-ui text-secondary">
                    A change holds for every coming run. Runs that already started keep what they were.
                </p>
            ) : null}
            {creating ? (
                <p className="mt-4 px-2 text-ui text-secondary">
                    {power === 'own_app'
                        ? 'Your app does this on your own plan with it. If no app asks within two hours, the run fails.'
                        : keys
                          ? 'Runs work on their own, use your provider account and can cost money.'
                          : 'Runs work on their own and use your AI usage.'}
                </p>
            ) : null}

            {provider !== null && money?.state === 'paused' ? (
                <p className="mt-4 px-2 text-ui text-text">
                    No AI usage is left. This run will only start if your plan renews or you buy credits first.
                </p>
            ) : null}

            {wall !== null ? (
                <PlanNotice wall={wall} onPlan={seePlan} className="mt-4 px-2" />
            ) : refusal !== null ? (
                <p role="alert" className="mt-4 px-2 text-ui text-danger">
                    {refusal.message}
                </p>
            ) : null}

            <div className="mt-6">
                <Button type="submit" variant="primary" loading={pending}>
                    {creating ? 'Plan run' : 'Save'}
                </Button>
            </div>
        </form>
    );
}

/** The chosen model as the picker shows it: the listed one, or the id alone when the list lacks it. */
function modelOf(id: string, provider: NonNullable<(typeof PROVIDER_OF)[Power]>, listed: readonly Model[]): Model {
    return listed.find((model) => model.provider === provider && model.id === id) ?? { provider, id, name: id };
}
