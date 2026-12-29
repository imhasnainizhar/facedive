// The panel's property rows, and which of them each kind has.

import { useId, useRef } from 'react';
import type { ComponentType, ReactNode } from 'react';
import { Icon, SelectControl, cx } from '@/components/ui';
import type { SelectOption } from '@/components/ui';
import { clock, durationLabel } from './dates';
import { CLEARED_DATE, typedDate } from './form';
import type { FormErrors, FormValues } from './form';
import { PropIcon } from './icons';
import type { PropertyIcon } from './icons';
import type { ItemKind } from './kinds';
import { TAG_LABEL, TAGS } from './tints';
import { googleLink } from '@/features/connections/api';
import type { Event, Tag } from '@/types';

type RowsProps = {
    values: FormValues;
    errors: FormErrors;
    creating: boolean;
    readOnly: boolean;
    change: (patch: Partial<FormValues>) => void;
};

const START_MINUTES = Array.from({ length: 96 }, (_, index) => index * 15);
const DURATIONS = [5, 15, 30, 45, 60, 90, 120, 180, 240, 480, 720, 1440];
const NO_TIME = { value: '', label: 'No time' };
const TAG_OPTIONS = [{ value: '', label: 'No tag' }, ...TAGS.map((tag) => ({ value: tag, label: TAG_LABEL[tag] }))];
const STATUS_OPTIONS = [
    { value: 'todo', label: 'To do' },
    { value: 'done', label: 'Done' },
];

const VALUE_CLASSES =
    'h-[34px] w-full min-w-0 rounded-row border-0 bg-transparent px-2 text-ui text-text hover:bg-hover focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-accent-text disabled:cursor-not-allowed disabled:opacity-60 pointer-coarse:h-11 [color-scheme:dark] tabular-nums';

/** The usual choices, and the item's own value where it is not one of them. */
function minuteOptions(
    usual: readonly number[],
    current: number | null,
    label: (minutes: number) => string,
): SelectOption[] {
    const all = current === null || usual.includes(current) ? usual : [...usual, current].sort((a, b) => a - b);
    return all.map((minutes) => ({ value: String(minutes), label: label(minutes) }));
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
                className="flex h-[34px] w-[112px] shrink-0 items-center gap-2 text-ui text-secondary sm:w-[140px] pointer-coarse:h-11"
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

/** Date, time and length. An item that is `optional` here may have no day, and no time on its day. */
function WhenRows({ values, errors, readOnly, change, optional }: RowsProps & { optional: boolean }) {
    const dateBox = useRef<HTMLInputElement>(null);

    function clearDate() {
        // React leaves a half-typed date in the box, as its value is already "".
        if (dateBox.current !== null) dateBox.current.value = '';
        change(CLEARED_DATE);
    }

    return (
        <>
            <Property icon="calendar" label="Date" error={errors.date}>
                {({ id, describedBy }) => (
                    <div className="flex items-center">
                        <input
                            ref={dateBox}
                            id={id}
                            type="date"
                            value={values.date}
                            disabled={readOnly}
                            aria-describedby={describedBy}
                            onChange={(event) => change(typedDate(event.target.value))}
                            className={cx(VALUE_CLASSES, '[&::-webkit-calendar-picker-indicator]:opacity-60')}
                        />
                        {optional && !readOnly && (values.date !== '' || values.startMinute !== null) ? (
                            <button
                                type="button"
                                onClick={clearDate}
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
                    <SelectControl
                        id={id}
                        options={[
                            ...(optional ? [NO_TIME] : []),
                            ...minuteOptions(START_MINUTES, values.startMinute, clock),
                        ]}
                        value={values.startMinute === null ? '' : String(values.startMinute)}
                        disabled={readOnly || (optional && values.date === '')}
                        aria-describedby={describedBy}
                        onChange={(event) => {
                            const next = event.target.value;
                            change({ startMinute: next === '' ? null : Number(next) });
                        }}
                        className={VALUE_CLASSES}
                    />
                )}
            </Property>

            {values.startMinute !== null ? (
                <Property icon="hourglass" label="Duration" error={errors.duration}>
                    {({ id, describedBy }) => (
                        <SelectControl
                            id={id}
                            options={minuteOptions(DURATIONS, values.durationMinutes, durationLabel)}
                            value={String(values.durationMinutes)}
                            disabled={readOnly}
                            aria-describedby={describedBy}
                            onChange={(event) => change({ durationMinutes: Number(event.target.value) })}
                            className={VALUE_CLASSES}
                        />
                    )}
                </Property>
            ) : null}
        </>
    );
}

function TaskRows(props: RowsProps) {
    const { values, creating, change } = props;

    return (
        <>
            <WhenRows {...props} optional />
            <Property icon="tag" label="Tag">
                {({ id }) => (
                    <SelectControl
                        id={id}
                        options={TAG_OPTIONS}
                        value={values.tag ?? ''}
                        onChange={(event) => {
                            const next = event.target.value;
                            change({ tag: TAGS.find((tag): tag is Tag => tag === next) ?? null });
                        }}
                        className={VALUE_CLASSES}
                    />
                )}
            </Property>
            {creating ? null : (
                <Property icon="status" label="Status">
                    {({ id }) => (
                        <SelectControl
                            id={id}
                            options={STATUS_OPTIONS}
                            value={values.status}
                            onChange={(event) => change({ status: event.target.value === 'done' ? 'done' : 'todo' })}
                            className={VALUE_CLASSES}
                        />
                    )}
                </Property>
            )}
        </>
    );
}

const OUTPUT_CLASSES = 'block px-2 py-[7px] text-ui text-text pointer-coarse:py-3';

/** An all-day event has a first day to choose; how many days it covers is only shown. */
function AllDayRows({ values, errors, readOnly, change }: RowsProps) {
    const days = values.days ?? 1;

    return (
        <>
            <Property icon="calendar" label="Date" error={errors.date}>
                {({ id, describedBy }) => (
                    <input
                        id={id}
                        type="date"
                        value={values.date}
                        disabled={readOnly}
                        aria-describedby={describedBy}
                        onChange={(event) => change({ date: event.target.value })}
                        className={cx(VALUE_CLASSES, '[&::-webkit-calendar-picker-indicator]:opacity-60')}
                    />
                )}
            </Property>
            <Property icon="clock" label="Time">
                {({ id }) => (
                    <output id={id} className={OUTPUT_CLASSES}>
                        {days === 1 ? 'All day' : `All day, ${days} days`}
                    </output>
                )}
            </Property>
        </>
    );
}

function EventRows(props: RowsProps) {
    return props.values.days === undefined ? <WhenRows {...props} optional={false} /> : <AllDayRows {...props} />;
}

const ONLY_IN_GOOGLE = 'can only be changed in Google Calendar.';
const READ_ONLY_WORDS: Record<NonNullable<Event['readOnlyWhy']>, string> = {
    repeats: `This event repeats, so it ${ONLY_IN_GOOGLE}`,
    guests: `This event has guests, so it ${ONLY_IN_GOOGLE}`,
    not_yours: `This event is someone else\u2019s, so it ${ONLY_IN_GOOGLE}`,
    birthday: `This is a birthday, so it ${ONLY_IN_GOOGLE}`,
};

/** Where an event from Google opens, and why it cannot be changed here when it cannot (BR-GOO-03, 04). */
export function GoogleSource({ link, editable, readOnlyWhy }: Pick<Event, 'link' | 'editable' | 'readOnlyWhy'>) {
    const safe = googleLink(link);

    return (
        <>
            <Property icon="plug" label="Source">
                {({ id }) => (
                    <div id={id} className={OUTPUT_CLASSES}>
                        Google Calendar
                        {safe === null ? null : (
                            <a
                                href={safe}
                                target="_blank"
                                rel="noopener noreferrer"
                                className="ml-3 whitespace-nowrap text-accent-text underline underline-offset-2 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent-text"
                            >
                                Open
                                <span className="sr-only"> in Google Calendar</span>
                            </a>
                        )}
                    </div>
                )}
            </Property>
            {editable ? null : (
                <p className="mt-2 px-2 text-small text-secondary">
                    {readOnlyWhy === null ? `This event ${ONLY_IN_GOOGLE}` : READ_ONLY_WORDS[readOnlyWhy]}
                </p>
            )}
        </>
    );
}

export const KIND_ROWS: Record<ItemKind, ComponentType<RowsProps>> = { task: TaskRows, event: EventRows };
