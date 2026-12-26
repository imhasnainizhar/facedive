import { useEffect, useId, useRef, useState } from 'react';
import type { KeyboardEvent, ReactNode } from 'react';
import { Button, Icon, cx } from '@/components/ui';
import type { Outcome } from './api';
import { clock, durationLabel } from './dates';
import type { IsoDate } from './dates';
import { PropIcon } from './icons';
import type { PropertyIcon } from './icons';
import { EMPTY_VALUES, eventErrors, newKey, taskErrors, valuesOfEvent, valuesOfTask } from './form';
import type { FormErrors, FormValues } from './form';
import { KIND_LABEL } from './kinds';
import type { ItemKind } from './kinds';
import { TAG_LABEL, TAGS } from './tints';
import type { Event, Limit, Tag, Task } from '@/types';

export type PanelTarget =
    | { mode: 'create'; kind: ItemKind; seed: { date: string; startMinute: number | null } }
    | { mode: 'edit'; kind: 'task'; task: Task }
    | { mode: 'edit'; kind: 'event'; event: Event };

export type Submission = { kind: ItemKind; values: FormValues; key: string; target: PanelTarget };

type Props = {
    target: PanelTarget;
    timeZone: string;
    today: IsoDate;
    limit: Limit | null;
    onSubmit: (submission: Submission) => Promise<Outcome>;
    onDelete: () => void;
    onClose: () => void;
};

const START_OPTIONS = Array.from({ length: 96 }, (_, index) => index * 15);
const DURATIONS = [5, 15, 30, 45, 60, 90, 120, 180, 240, 480, 720, 1440];
const LIMIT_NOTICE_FROM = 40;

const VALUE_CLASSES =
    'h-[34px] w-full min-w-0 rounded-row border-0 bg-transparent px-2 text-ui text-text hover:bg-hover focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-accent-text disabled:cursor-not-allowed disabled:opacity-60 pointer-coarse:h-11 [color-scheme:dark] tabular-nums';

function initialValues(target: PanelTarget, timeZone: string): FormValues {
    if (target.mode === 'create') {
        return { ...EMPTY_VALUES, date: target.seed.date, startMinute: target.seed.startMinute };
    }
    return target.kind === 'task' ? valuesOfTask(target.task) : valuesOfEvent(target.event, timeZone);
}

function Property({
    icon,
    label,
    error,
    children,
}: {
    icon: PropertyIcon | 'calendar' | 'plug';
    label: string;
    error?: string | undefined;
    children: (ids: { id: string; describedBy: string | undefined }) => ReactNode;
}) {
    const id = useId();
    const errorId = `${id}-error`;

    return (
        <div className="flex items-start">
            <label
                htmlFor={id}
                className="flex h-[34px] w-[112px] shrink-0 items-center gap-2 text-ui text-secondary sm:w-[140px]"
            >
                {icon === 'calendar' || icon === 'plug' ? <Icon name={icon} size={16} /> : <PropIcon name={icon} />}
                {label}
            </label>
            <div className="min-w-0 flex-1">
                {children({ id, describedBy: error ? errorId : undefined })}
                {error ? (
                    <p id={errorId} className="px-2 pb-1 text-small text-danger">
                        {error}
                    </p>
                ) : null}
            </div>
        </div>
    );
}

export function ItemPanel({ target, timeZone, today, limit, onSubmit, onDelete, onClose }: Props) {
    const [kind, setKind] = useState<ItemKind>(target.kind);
    const [values, setValues] = useState<FormValues>(() => initialValues(target, timeZone));
    const [errors, setErrors] = useState<FormErrors>({});
    const [refusal, setRefusal] = useState<string | null>(null);
    const [pending, setPending] = useState(false);
    const [key] = useState(newKey);
    const sending = useRef(false);
    const titleBox = useRef<HTMLTextAreaElement>(null);
    const closeButton = useRef<HTMLButtonElement>(null);
    const titleId = useId();
    const titleErrorId = `${titleId}-error`;

    const readOnly = target.mode === 'edit' && target.kind === 'event' && target.event.source === 'google';
    const creating = target.mode === 'create';
    const isTask = kind === 'task';
    const heading = creating ? `New ${KIND_LABEL[kind].toLowerCase()}` : `${KIND_LABEL[kind]} details`;

    // Focus goes into the panel and comes back to where it was when the panel closes.
    useEffect(() => {
        const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        (readOnly ? closeButton.current : titleBox.current)?.focus();
        return () => {
            if (opener !== null && opener.isConnected) opener.focus();
            else document.querySelector<HTMLElement>('main')?.focus();
        };
    }, [readOnly]);

    function change(patch: Partial<FormValues>) {
        setValues((now) => ({ ...now, ...patch }));
    }

    function chooseKind(next: ItemKind) {
        if (next === kind) return;
        setKind(next);
        setErrors({});
        // An event always has a day and a start; a task may have neither.
        if (next === 'event') {
            change({ date: values.date === '' ? today : values.date, startMinute: values.startMinute ?? 540 });
        }
    }

    async function submit() {
        if (sending.current || readOnly) return;
        const found = isTask ? taskErrors(values) : eventErrors(values);
        setErrors(found);
        if (Object.keys(found).length > 0) {
            if (found.title !== undefined) titleBox.current?.focus();
            return;
        }
        sending.current = true;
        setPending(true);
        setRefusal(null);
        const result = await onSubmit({ kind, values, key, target });
        sending.current = false;
        setPending(false);
        if (result.ok) onClose();
        else setRefusal(result.message);
    }

    function onKeyDown(event: KeyboardEvent) {
        if (event.key === 'Escape' && !event.defaultPrevented) {
            event.stopPropagation();
            onClose();
        }
    }

    const showLimit = creating && isTask && limit !== null && limit.used >= LIMIT_NOTICE_FROM;
    const durationOptions = DURATIONS.includes(values.durationMinutes)
        ? DURATIONS
        : [...DURATIONS, values.durationMinutes].sort((a, b) => a - b);

    return (
        <div
            role="dialog"
            aria-label={heading}
            onKeyDown={onKeyDown}
            className="fixed inset-y-0 right-0 z-30 flex w-full flex-col overflow-y-auto bg-page shadow-float sm:w-[420px]"
        >
            <div className="flex h-11 shrink-0 items-center gap-1 pl-2.5 pr-2">
                <button
                    ref={closeButton}
                    type="button"
                    aria-label="Close"
                    onClick={onClose}
                    className="grid size-7 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:size-11"
                >
                    <Icon name="x" size={18} />
                </button>
                {creating ? (
                    <div role="radiogroup" aria-label="What to add" className="ml-1 flex gap-1">
                        {(['task', 'event'] as const).map((option) => (
                            <button
                                key={option}
                                type="button"
                                role="radio"
                                aria-checked={kind === option}
                                onClick={() => chooseKind(option)}
                                className={cx(
                                    'h-7 rounded-row px-2.5 text-ui font-medium hover:bg-hover focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent-text pointer-coarse:h-11',
                                    kind === option ? 'bg-selected text-text' : 'text-secondary',
                                )}
                            >
                                {KIND_LABEL[option]}
                            </button>
                        ))}
                    </div>
                ) : (
                    <span className="flex-1 pl-1.5 text-ui text-secondary">{KIND_LABEL[kind]}</span>
                )}
                <span className="flex-1" />
                {creating || readOnly ? null : (
                    <Button variant="text" onClick={onDelete}>
                        Delete
                    </Button>
                )}
            </div>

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
                    readOnly={readOnly}
                    placeholder={isTask ? 'New task' : 'New event'}
                    aria-invalid={errors.title ? true : undefined}
                    aria-describedby={errors.title ? titleErrorId : undefined}
                    onChange={(event) => change({ title: event.target.value.replace(/\n/g, ' ') })}
                    onKeyDown={(event) => {
                        if (event.key === 'Enter' && !event.shiftKey) {
                            event.preventDefault();
                            void submit();
                        }
                    }}
                    className="mb-2 block min-h-11 w-full resize-none rounded-row border-0 bg-transparent px-2 text-[32px] font-bold leading-10 text-text [field-sizing:content] placeholder:text-faint focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-accent-text"
                />
                {errors.title ? (
                    <p id={titleErrorId} className="mb-2 px-2 text-small text-danger">
                        {errors.title}
                    </p>
                ) : null}

                <Property icon="calendar" label="Date" error={errors.date}>
                    {({ id, describedBy }) => (
                        <div className="flex items-center">
                            <input
                                id={id}
                                type="date"
                                value={values.date}
                                disabled={readOnly}
                                aria-describedby={describedBy}
                                onChange={(event) => {
                                    const date = event.target.value;
                                    change(isTask && date === '' ? { date, startMinute: null } : { date });
                                }}
                                className={VALUE_CLASSES}
                            />
                            {isTask && values.date !== '' && !readOnly ? (
                                <button
                                    type="button"
                                    onClick={() => change({ date: '', startMinute: null })}
                                    className="ml-1 h-7 shrink-0 rounded-row px-2 text-ui text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent-text pointer-coarse:h-11"
                                >
                                    Clear
                                </button>
                            ) : null}
                        </div>
                    )}
                </Property>

                <Property icon="clock" label="Time" error={errors.time}>
                    {({ id, describedBy }) => (
                        <select
                            id={id}
                            value={values.startMinute === null ? '' : String(values.startMinute)}
                            disabled={readOnly || (isTask && values.date === '')}
                            aria-describedby={describedBy}
                            onChange={(event) => {
                                const next = event.target.value;
                                change({ startMinute: next === '' ? null : Number(next) });
                            }}
                            className={VALUE_CLASSES}
                        >
                            {isTask ? <option value="">No time</option> : null}
                            {START_OPTIONS.map((minute) => (
                                <option key={minute} value={minute}>
                                    {clock(minute)}
                                </option>
                            ))}
                        </select>
                    )}
                </Property>

                {values.startMinute !== null ? (
                    <Property icon="hourglass" label="Duration" error={errors.duration}>
                        {({ id, describedBy }) => (
                            <select
                                id={id}
                                value={values.durationMinutes}
                                disabled={readOnly}
                                aria-describedby={describedBy}
                                onChange={(event) => change({ durationMinutes: Number(event.target.value) })}
                                className={VALUE_CLASSES}
                            >
                                {durationOptions.map((minutes) => (
                                    <option key={minutes} value={minutes}>
                                        {durationLabel(minutes)}
                                    </option>
                                ))}
                            </select>
                        )}
                    </Property>
                ) : null}

                {isTask ? (
                    <>
                        <Property icon="tag" label="Tag">
                            {({ id }) => (
                                <select
                                    id={id}
                                    value={values.tag ?? ''}
                                    onChange={(event) => {
                                        const next = event.target.value;
                                        change({ tag: TAGS.find((tag): tag is Tag => tag === next) ?? null });
                                    }}
                                    className={VALUE_CLASSES}
                                >
                                    <option value="">Empty</option>
                                    {TAGS.map((tag) => (
                                        <option key={tag} value={tag}>
                                            {TAG_LABEL[tag]}
                                        </option>
                                    ))}
                                </select>
                            )}
                        </Property>
                        {creating ? null : (
                            <Property icon="status" label="Status">
                                {({ id }) => (
                                    <select
                                        id={id}
                                        value={values.status}
                                        onChange={(event) =>
                                            change({ status: event.target.value === 'done' ? 'done' : 'todo' })
                                        }
                                        className={VALUE_CLASSES}
                                    >
                                        <option value="todo">To do</option>
                                        <option value="done">Done</option>
                                    </select>
                                )}
                            </Property>
                        )}
                    </>
                ) : null}

                {readOnly ? (
                    <div className="flex items-start">
                        <span className="flex h-[34px] w-[112px] shrink-0 items-center gap-2 text-ui text-secondary sm:w-[140px]">
                            <Icon name="plug" size={16} />
                            Source
                        </span>
                        <span className="px-2 py-[7px] text-ui text-text">Google Calendar</span>
                    </div>
                ) : null}

                {refusal !== null ? (
                    <p role="alert" className="mt-4 px-2 text-ui text-danger">
                        {refusal}
                    </p>
                ) : null}
                {showLimit && limit !== null ? (
                    <p className="mt-4 px-2 text-ui tabular-nums text-secondary">
                        {limit.used} of {limit.max} new tasks used this month
                    </p>
                ) : null}

                {readOnly ? null : (
                    <div className="mt-6 px-2">
                        <Button type="submit" variant="primary" loading={pending}>
                            {creating ? `Add ${KIND_LABEL[kind].toLowerCase()}` : 'Save'}
                        </Button>
                    </div>
                )}
            </form>
        </div>
    );
}
