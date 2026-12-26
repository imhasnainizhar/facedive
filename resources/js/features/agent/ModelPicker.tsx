import { useEffect, useId, useMemo, useRef, useState } from 'react';
import type { FormEvent, KeyboardEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Icon } from '@/components/ui/Icon';
import { Spinner } from '@/components/ui/Spinner';
import { SelectControl } from '@/components/ui/Select';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { cx } from '@/components/ui/cx';
import type { Model, Provider } from '@/types';

export const PROVIDER_NAMES: Record<Provider, string> = {
    anthropic: 'Anthropic',
    openai: 'OpenAI',
    google: 'Google',
    local: 'Local models',
};

const ORDER: readonly Provider[] = ['anthropic', 'openai', 'google', 'local'];
/** Above this many models the list gets a search field. */
const SEARCHABLE_FROM = 9;

type Props = {
    value: Model | null;
    models: readonly Model[];
    /** Providers whose list could not be fetched, with the sentence to show. */
    failed: readonly { provider: Provider; message: string }[];
    loading: boolean;
    onPick: (model: Model) => void;
    /** What the control is for ("Default model"); read out with the chosen name. */
    label: string;
    /** A smaller trigger for the chat panel. */
    compact?: boolean;
    /** Open the list above the control, for one that sits at the bottom of the screen. */
    up?: boolean;
};

const ROW =
    'flex min-h-8 w-full items-center gap-2 rounded-row px-2 text-left text-ui text-text hover:bg-hover focus-visible:bg-selected focus-visible:outline-none active:bg-selected pointer-coarse:min-h-11';

/** The providers a typed name can go to: the ones that have models or a list that failed, else the three with keys. */
function providersOf(models: readonly Model[], failed: Props['failed']): Provider[] {
    const present = ORDER.filter(
        (provider) =>
            models.some((model) => model.provider === provider) || failed.some((f) => f.provider === provider),
    );
    return present.length > 0 ? present : ORDER.filter((provider) => provider !== 'local');
}

/** Choose a model: grouped by provider, searchable when long, and a way to type a name the provider did not list. */
export function ModelPicker({ value, models, failed, loading, onPick, label, compact = false, up = false }: Props) {
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [typing, setTyping] = useState(false);
    const [typedProvider, setTypedProvider] = useState<Provider | null>(null);
    const [typedName, setTypedName] = useState('');
    const root = useRef<HTMLDivElement>(null);
    const trigger = useRef<HTMLButtonElement>(null);
    const panel = useRef<HTMLDivElement>(null);
    const popoverId = useId();
    const nameId = useId();
    const providerId = useId();

    const searchable = models.length >= SEARCHABLE_FROM;
    const words = query.trim().toLowerCase();
    const shown = useMemo(
        () =>
            words === ''
                ? models
                : models.filter((model) =>
                      `${model.name} ${model.id} ${PROVIDER_NAMES[model.provider]}`.toLowerCase().includes(words),
                  ),
        [models, words],
    );
    const providers = providersOf(models, failed);
    const chosenProvider = typedProvider !== null && providers.includes(typedProvider) ? typedProvider : providers[0];
    const groups = ORDER.map((provider) => ({
        provider,
        models: shown.filter((model) => model.provider === provider),
        problem: failed.find((entry) => entry.provider === provider),
    })).filter((group) => group.models.length > 0 || group.problem !== undefined);

    useEffect(() => {
        if (typing) document.getElementById(nameId)?.focus();
    }, [typing, nameId]);

    function close(returnFocus: boolean) {
        setOpen(false);
        setQuery('');
        setTyping(false);
        setTypedName('');
        if (returnFocus) trigger.current?.focus();
    }

    function pick(model: Model) {
        close(true);
        onPick(model);
    }

    useEffect(() => {
        if (!open) return;
        const first = panel.current?.querySelector<HTMLElement>('[data-nav]');
        first?.focus({ preventScroll: true });
        panel.current?.scrollIntoView({ block: 'nearest' });

        function onPointerDown(event: PointerEvent) {
            if (root.current !== null && !root.current.contains(event.target as Node)) close(false);
        }

        document.addEventListener('pointerdown', onPointerDown);
        return () => document.removeEventListener('pointerdown', onPointerDown);
    }, [open]);

    function onKeyDown(event: KeyboardEvent) {
        if (event.key === 'Escape') {
            event.preventDefault();
            event.stopPropagation();
            return close(true);
        }
        const stops = [...(panel.current?.querySelectorAll<HTMLElement>('[data-nav]') ?? [])];
        const at = stops.findIndex((stop) => stop === document.activeElement);
        const typingInField = event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement;
        const move = (to: number) => {
            event.preventDefault();
            stops[(to + stops.length) % stops.length]?.focus();
        };
        if (event.key === 'ArrowDown' && !(event.target instanceof HTMLSelectElement)) return move(at + 1);
        if (event.key === 'ArrowUp' && !(event.target instanceof HTMLSelectElement)) return move(at - 1);
        if (!typingInField && event.key === 'Home') return move(0);
        if (!typingInField && event.key === 'End') return move(stops.length - 1);
    }

    function submitTyped(event: FormEvent) {
        event.preventDefault();
        const id = typedName.trim();
        if (id === '' || chosenProvider === undefined) return;
        pick({ provider: chosenProvider, id, name: id });
    }

    return (
        <div
            ref={root}
            className={cx('relative', compact ? 'inline-block max-w-full' : 'block w-full sm:w-[220px]')}
            onBlur={(event) => {
                const next = event.relatedTarget;
                if (open && next instanceof Node && !event.currentTarget.contains(next)) close(false);
            }}
        >
            <button
                ref={trigger}
                type="button"
                aria-label={`${label}: ${value?.name ?? 'none chosen'}`}
                aria-haspopup="true"
                aria-expanded={open}
                aria-controls={open ? popoverId : undefined}
                onClick={() => (open ? close(false) : setOpen(true))}
                onKeyDown={(event) => {
                    if (event.key === 'ArrowDown' && !open) {
                        event.preventDefault();
                        setOpen(true);
                    }
                }}
                className={cx(
                    'flex w-full items-center justify-between gap-2 rounded-row border border-field px-3 text-text hover:border-white/[.55] aria-expanded:bg-selected pointer-coarse:min-h-11',
                    'focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-accent-text',
                    compact ? 'h-7 text-small font-medium' : 'h-9 text-ui',
                )}
            >
                <span className={cx('min-w-0 truncate', value === null && 'text-secondary')}>
                    {value?.name ?? (loading ? 'Loading models' : 'Choose a model')}
                </span>
                {loading ? <Spinner /> : <Icon name="chevron-down" size={14} className="flex-none text-secondary" />}
            </button>
            {open ? (
                <div
                    ref={panel}
                    id={popoverId}
                    role="group"
                    aria-label={label}
                    onKeyDown={onKeyDown}
                    className={cx(
                        'absolute left-0 z-30 w-[min(20rem,calc(100vw-2rem))] rounded-panel bg-popover p-1 shadow-float',
                        up ? 'bottom-full mb-1' : 'mt-1 sm:left-auto sm:right-0',
                    )}
                >
                    {searchable ? (
                        <div className="p-1">
                            <input
                                data-nav
                                type="search"
                                aria-label="Search models"
                                placeholder="Search models"
                                autoComplete="off"
                                value={query}
                                onChange={(event) => setQuery(event.target.value)}
                                className={FIELD_CLASSES}
                            />
                        </div>
                    ) : null}
                    <div role="listbox" aria-label={label} className="max-h-64 overflow-y-auto">
                        {groups.map((group) => (
                            <div key={group.provider} role="group" aria-label={PROVIDER_NAMES[group.provider]}>
                                <div
                                    aria-hidden="true"
                                    className="px-2 pb-0.5 pt-2 text-small font-medium text-secondary"
                                >
                                    {PROVIDER_NAMES[group.provider]}
                                </div>
                                {group.models.map((model) => {
                                    const chosen = value?.provider === model.provider && value.id === model.id;
                                    return (
                                        <button
                                            key={model.id}
                                            data-nav
                                            type="button"
                                            role="option"
                                            aria-selected={chosen}
                                            title={model.id}
                                            onClick={() => pick(model)}
                                            className={ROW}
                                        >
                                            <span className="min-w-0 flex-1 truncate">{model.name}</span>
                                            {chosen ? (
                                                <Icon name="check" size={14} className="flex-none text-accent-text" />
                                            ) : null}
                                        </button>
                                    );
                                })}
                                {group.problem === undefined ? null : (
                                    <p className="px-2 py-1.5 text-small text-secondary">
                                        {`Could not load ${PROVIDER_NAMES[group.provider]} models. ${group.problem.message}`}
                                    </p>
                                )}
                            </div>
                        ))}
                    </div>
                    {groups.length === 0 ? (
                        <p role="status" className="flex items-center gap-2 px-2 py-2 text-ui text-secondary">
                            {loading ? <Spinner /> : null}
                            {loading
                                ? 'Loading models'
                                : words === ''
                                  ? 'No models yet. Add a key in Settings, AI models.'
                                  : 'No model matches.'}
                        </p>
                    ) : null}
                    <div className="mt-1 border-t border-hairline pt-1">
                        {typing ? (
                            <form onSubmit={submitTyped} className="flex flex-col gap-2 p-2">
                                <div className="flex flex-col gap-1">
                                    <label htmlFor={providerId} className="text-small font-medium">
                                        Provider
                                    </label>
                                    <SelectControl
                                        id={providerId}
                                        data-nav
                                        className={FIELD_CLASSES}
                                        value={chosenProvider ?? ''}
                                        onChange={(event) => {
                                            const next = providers.find((provider) => provider === event.target.value);
                                            if (next !== undefined) setTypedProvider(next);
                                        }}
                                        options={providers.map((provider) => ({
                                            value: provider,
                                            label: PROVIDER_NAMES[provider],
                                        }))}
                                    />
                                </div>
                                <div className="flex flex-col gap-1">
                                    <label htmlFor={nameId} className="text-small font-medium">
                                        Model name
                                    </label>
                                    <input
                                        id={nameId}
                                        data-nav
                                        type="text"
                                        autoComplete="off"
                                        autoCapitalize="off"
                                        spellCheck={false}
                                        value={typedName}
                                        onChange={(event) => setTypedName(event.target.value)}
                                        className={FIELD_CLASSES}
                                    />
                                </div>
                                <div>
                                    <Button type="submit" data-nav disabled={typedName.trim() === ''}>
                                        Use this model
                                    </Button>
                                </div>
                            </form>
                        ) : (
                            <button
                                data-nav
                                type="button"
                                onClick={() => {
                                    setTyping(true);
                                }}
                                className={ROW}
                            >
                                <Icon name="plus" size={16} className="flex-none text-secondary" />
                                Use another model
                            </button>
                        )}
                    </div>
                </div>
            ) : null}
        </div>
    );
}
