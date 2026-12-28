import { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Button, Icon, cx } from '@/components/ui';
import { useNeedsPro } from '@/features/billing/access';
import { GONE, googleVersion } from './api';
import type { Outcome } from './api';
import type { IsoDate } from './dates';
import { EMPTY_VALUES, editsKept, newKey } from './form';
import type { Draft, FormErrors, FormValues } from './form';
import { KINDS } from './kinds';
import type { ItemKind, ItemOf } from './kinds';
import { GoogleSource, KIND_ROWS } from './rows';
import { rangeOf } from './select';
import type { Range } from './select';
import type { Event, Limit } from '@/types';

type Props = {
    /** What the panel opens with; its `target` is kept up to date with the item. */
    draft: Draft;
    timeZone: string;
    today: IsoDate;
    limit: Limit | null;
    /** `seen` is the event as the panel was opened with it; null for anything else. */
    onSubmit: (draft: Draft, values: FormValues, seen: Event | null) => Promise<Outcome>;
    onDelete: () => void;
    onClose: () => void;
    onRange: (range: Range | null) => void;
    /** A save was refused after this panel had gone. */
    onRefusedLate: (draft: Draft, title: string) => void;
    /** What stands under the form and saves on its own: a task's files. `seePlan` leaves for the plan, keeping the draft. */
    below?: (seePlan: () => void) => ReactNode;
    onSeePlan: (draft: Draft) => void;
};

const LIMIT_NOTICE_FROM = 40;
const CREATABLE: readonly ItemKind[] = ['task', 'event'];

function valuesOf<K extends ItemKind>(kind: K, item: ItemOf[K], timeZone: string): FormValues {
    return KINDS[kind].form.valuesOf(item, timeZone);
}

function isReadOnly<K extends ItemKind>(kind: K, item: ItemOf[K]): boolean {
    return KINDS[kind].readOnly(item);
}

/** The page's `data-item-panel` flag while the panel is open; the agent stands beside it by it (--agent-right). */
export const ITEM_PANEL_FLAG = 'itemPanel';

/** An input method is still turning keys into text; Enter and Escape are for it. Safari only says so by code 229. */
export function isComposing(event: Pick<KeyboardEvent, 'isComposing' | 'keyCode'>): boolean {
    return event.isComposing || event.keyCode === 229;
}

type ShellProps = {
    /** What a screen reader calls the panel; also its heading unless `header` is given. */
    label: string;
    onClose: () => void;
    /** What stands beside the close button; the label by default. */
    header?: ReactNode;
    children: ReactNode;
};

/** The side panel both the items and the runs sit in: not modal, closed by Escape, and it gives the focus back. */
export function PanelShell({ label, onClose, header, children }: ShellProps) {
    // Taken while rendering: a form inside puts the focus on its own title before any effect runs.
    const [opener] = useState(() =>
        typeof document !== 'undefined' && document.activeElement instanceof HTMLElement
            ? document.activeElement
            : null,
    );
    const panel = useRef<HTMLDivElement>(null);

    // The panel is not modal: Tab may leave it, and the page behind stays usable.
    useEffect(() => {
        // A form puts the focus on its own title; a view has nothing to type in, so the panel takes it.
        if (!panel.current?.contains(document.activeElement)) panel.current?.focus();
        return () => {
            // The focus went with the panel. When it is already on something else, it stays there.
            if (document.activeElement === document.body) opener?.focus();
        };
    }, [opener]);
    useEffect(() => {
        function onKeyDown(event: KeyboardEvent) {
            if (event.key !== 'Escape' || event.defaultPrevented || isComposing(event)) return;
            // A dialog over the panel closes first.
            if (document.querySelector('[aria-modal="true"]') !== null) return;
            opener?.focus();
            onClose();
        }

        document.addEventListener('keydown', onKeyDown);
        return () => document.removeEventListener('keydown', onKeyDown);
    }, [onClose, opener]);
    useEffect(() => {
        document.documentElement.dataset[ITEM_PANEL_FLAG] = 'open';
        return () => {
            delete document.documentElement.dataset[ITEM_PANEL_FLAG];
        };
    }, []);

    return (
        <div
            ref={panel}
            data-side-panel
            role="dialog"
            aria-label={label}
            tabIndex={-1}
            className="fixed inset-y-0 right-0 z-30 flex w-full flex-col overflow-y-auto bg-popover shadow-float outline-none sm:w-[420px]"
        >
            <div className="flex h-11 shrink-0 items-center gap-1 pl-2.5 pr-2 pointer-coarse:h-14">
                <button
                    type="button"
                    aria-label="Close"
                    onClick={() => {
                        opener?.focus();
                        onClose();
                    }}
                    className="grid size-7 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:size-11"
                >
                    <Icon name="x" size={18} />
                </button>
                {header ?? <span className="flex-1 pl-1.5 text-ui text-secondary">{label}</span>}
            </div>
            {children}
        </div>
    );
}

export function ItemPanel(props: Props) {
    const { draft, timeZone, today, limit, onSubmit, onDelete, onClose, onRange, onRefusedLate, onSeePlan, below } =
        props;
    const needsPro = useNeedsPro();
    const { target } = draft;
    const creating = target.mode === 'create';
    const [kind, setKind] = useState<ItemKind>(draft.kind);
    const [edits, setEdits] = useState(draft.edits);
    const [errors, setErrors] = useState<FormErrors>({});
    const [refusal, setRefusal] = useState(draft.refusal);
    const [code, setCode] = useState(draft.code ?? null);
    const [pending, setPending] = useState(false);
    const [key, setKey] = useState(draft.key);
    const [seen, setSeen] = useState(() => (target.mode === 'edit' && target.kind === 'event' ? target.item : null));
    const sending = useRef(false);
    const open = useRef(true);
    const titleBox = useRef<HTMLTextAreaElement>(null);
    const titleId = useId();
    const titleErrorId = `${titleId}-error`;

    const { label, counted, form } = KINDS[kind];
    const Rows = KIND_ROWS[kind];
    const readOnly = target.mode === 'edit' && isReadOnly(target.kind, target.item);
    const values: FormValues = {
        ...(target.mode === 'edit'
            ? valuesOf(target.kind, target.item, timeZone)
            : { ...EMPTY_VALUES, ...target.seed }),
        ...edits,
    };
    const range = creating ? rangeOf(kind, values) : null;
    // Before the paint, so the grid never shows the range of a moment ago.
    useLayoutEffect(() => onRange(range), [range?.date, range?.startMinute, range?.durationMinutes]);

    useEffect(() => {
        if (!readOnly) titleBox.current?.focus();
    }, [readOnly]);
    useEffect(() => {
        open.current = true;
        return () => {
            open.current = false;
        };
    }, []);

    function change(patch: Partial<FormValues>) {
        setEdits((now) => ({ ...now, ...patch }));
    }

    function chooseKind(next: ItemKind) {
        if (next === kind) return;
        setKind(next);
        setErrors({});
        change(KINDS[next].form.filledIn(values, today));
    }

    async function submit() {
        if (sending.current || readOnly) return;
        const found = form.errors(values);
        setErrors(found);
        if (Object.keys(found).length > 0) {
            if (found.title !== undefined) titleBox.current?.focus();
            return;
        }
        sending.current = true;
        setPending(true);
        setRefusal(null);
        setCode(null);
        const sent: Draft = { key, target, kind, edits, refusal: null };
        const result = await onSubmit(sent, values, seen);
        const theirs = result.ok ? null : googleVersion(result);
        // Google's version is shown now: what was typed over a field it changed goes, the rest stays (BR-GOO-06).
        const kept = (typed: Partial<FormValues>) =>
            seen === null || theirs === null ? typed : editsKept(seen, theirs, typed);
        const nextKey = !result.ok && creating && result.code === GONE ? newKey() : key;
        if (!open.current) {
            if (!result.ok)
                onRefusedLate(
                    { ...sent, key: nextKey, edits: kept(edits), refusal: result.message },
                    values.title.trim(),
                );
            return;
        }
        sending.current = false;
        setPending(false);
        setKey(nextKey);
        setEdits(kept);
        if (theirs !== null) setSeen(theirs);
        if (result.ok) onClose();
        else {
            setRefusal(result.message);
            setCode(result.code);
        }
    }

    const seePlan = () => onSeePlan({ key, target, kind, edits, refusal, code });

    const showLimit = creating && counted && limit !== null && limit.used >= LIMIT_NOTICE_FROM;

    const header = creating ? (
        <>
            <div role="radiogroup" aria-label="What to add" className="ml-1 flex gap-1">
                {CREATABLE.map((option) => (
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
                        {KINDS[option].label}
                    </button>
                ))}
            </div>
            <span className="flex-1" />
        </>
    ) : (
        <>
            <span className="flex-1 pl-1.5 text-ui text-secondary">{label}</span>
            <span className="flex-1" />
            {readOnly ? null : (
                <Button variant="text" onClick={onDelete}>
                    Delete
                </Button>
            )}
        </>
    );

    return (
        <PanelShell
            label={creating ? `New ${label.toLowerCase()}` : `${label} details`}
            onClose={onClose}
            header={header}
        >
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
                    placeholder={`New ${label.toLowerCase()}`}
                    aria-invalid={errors.title ? true : undefined}
                    aria-describedby={errors.title ? titleErrorId : undefined}
                    onChange={(event) => change({ title: event.target.value.replace(/\n/g, ' ') })}
                    onKeyDown={(event) => {
                        if (event.key === 'Enter' && !event.shiftKey && !isComposing(event.nativeEvent)) {
                            event.preventDefault();
                            void submit();
                        }
                    }}
                    className="mb-2 block min-h-11 w-full resize-none rounded-row border-0 bg-transparent px-2 text-panel-title text-text [field-sizing:content] placeholder:text-faint focus-visible:outline-none focus-visible:shadow-[inset_0_-2px_0_var(--accent-text)] max-sm:py-[9px] max-sm:text-heading"
                />
                {errors.title ? (
                    <p id={titleErrorId} className="mb-2 px-2 text-small text-danger">
                        {errors.title}
                    </p>
                ) : null}

                <Rows values={values} errors={errors} creating={creating} readOnly={readOnly} change={change} />
                {target.mode === 'edit' &&
                target.kind === 'event' &&
                // An event made here turns read-only when Google gives it guests or a series.
                (target.item.source === 'google' || !target.item.editable) ? (
                    <GoogleSource {...target.item} />
                ) : null}

                {refusal !== null ? (
                    <p role="alert" className="mt-4 px-2 text-ui text-danger">
                        {refusal}
                    </p>
                ) : null}
                {refusal !== null && code === 'task_limit' && needsPro ? (
                    <div className="mt-2 px-2">
                        <Button onClick={seePlan}>See Pro</Button>
                    </div>
                ) : null}
                {showLimit && limit !== null ? (
                    <p className="mt-4 px-2 text-ui tabular-nums text-secondary">
                        {limit.used} of {limit.max} new tasks used this month
                    </p>
                ) : null}

                {readOnly ? null : (
                    <div className="mt-6">
                        <Button type="submit" variant="primary" loading={pending}>
                            {creating ? `Add ${label.toLowerCase()}` : 'Save'}
                        </Button>
                    </div>
                )}
            </form>
            {below?.(seePlan)}
        </PanelShell>
    );
}
