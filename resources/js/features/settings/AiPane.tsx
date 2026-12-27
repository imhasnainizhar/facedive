import { router, usePage } from '@inertiajs/react';
import { useEffect, useId, useRef, useState } from 'react';
import type { MouseEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Icon } from '@/components/ui/Icon';
import { Spinner } from '@/components/ui/Spinner';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { cx } from '@/components/ui/cx';
import { PROVIDER_NAMES } from '@/features/agent/api';
import { ModelPicker } from '@/features/agent/ModelPicker';
import { loadModels, useModels } from '@/features/agent/models';
import { useAsksForKeys } from '@/features/billing/access';
import { settledFocus, useStatus } from '@/features/agent/status';
import type { Say } from '@/features/agent/status';
import type { Provider, ProviderState, SharedProps } from '@/types';
import { chooseModel, isReady, loadAi, parseAiState, removeKey, saveKey, withKeyChange } from './aiApi';
import type { AiState, KeyChange } from './aiApi';

type KeyedProvider = Exclude<Provider, 'local'>;

const KEYED: readonly { id: KeyedProvider; note: string }[] = [
    { id: 'anthropic', note: 'For Claude models' },
    { id: 'openai', note: 'For GPT models' },
    { id: 'google', note: 'For Gemini models' },
];

const ROW = 'grid gap-2 border-b border-hairline py-4 sm:grid-cols-[180px_minmax(0,1fr)] sm:gap-4';

function RowLabel({ id, name, note }: { id?: string; name: string; note: string }) {
    return (
        <div className="sm:pt-1.5">
            <div id={id} className="text-ui font-medium">
                {name}
            </div>
            <div className="mt-0.5 text-small text-secondary">{note}</div>
        </div>
    );
}

type KeyRowProps = {
    provider: KeyedProvider;
    note: string;
    state: ProviderState;
    onChanged: (change: KeyChange) => void;
    say: Say;
};

/** One provider's key. What is typed lives in this component only: it is gone when the section is left. */
function KeyRow({ provider, note, state, onChanged, say }: KeyRowProps) {
    const name = PROVIDER_NAMES[provider];
    const [replacing, setReplacing] = useState(false);
    const [value, setValue] = useState('');
    const [checking, setChecking] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [asking, setAsking] = useState(false);
    const [removing, setRemoving] = useState(false);
    const errorId = useId();
    const labelId = useId();
    const row = useRef<HTMLDivElement>(null);
    const field = useRef<HTMLInputElement>(null);
    const question = useRef<HTMLDivElement>(null);
    const entering = !state.connected || replacing;

    async function save() {
        if (value.trim() === '' || checking) return;
        const typed = field.current;
        setChecking(true);
        setError(null);
        const result = await saveKey(provider, value.trim());
        setChecking(false);
        if (!result.ok) {
            setError(result.errors.key ?? result.message);
            return;
        }
        setValue('');
        setReplacing(false);
        onChanged(result.body);
        // The form is replaced by the saved key.
        if (typed !== null)
            settledFocus(
                typed,
                () => row.current,
                () => `${name} key saved`,
                say,
            );
    }

    function ask(event: MouseEvent<HTMLElement>) {
        setAsking(true);
        settledFocus(
            event.currentTarget,
            () => question.current,
            () => '',
            say,
        );
    }

    function keep(event: MouseEvent<HTMLElement>) {
        setAsking(false);
        settledFocus(
            event.currentTarget,
            () => row.current,
            () => '',
            say,
        );
    }

    function replace(event: MouseEvent<HTMLElement>) {
        setReplacing(true);
        settledFocus(
            event.currentTarget,
            () => field.current,
            () => '',
            say,
        );
    }

    function cancel(event: MouseEvent<HTMLElement>) {
        setReplacing(false);
        setValue('');
        setError(null);
        settledFocus(
            event.currentTarget,
            () => row.current,
            () => '',
            say,
        );
    }

    async function remove(event: MouseEvent<HTMLElement>) {
        const pressed = event.currentTarget;
        setRemoving(true);
        setError(null);
        const result = await removeKey(provider);
        setRemoving(false);
        setAsking(false);
        if (result.ok) onChanged(result.body);
        else setError(result.errors.key ?? result.message);
        // The question is gone either way; a refusal is read from its own alert.
        settledFocus(
            pressed,
            () => row.current,
            () => (result.ok ? `${name} key removed` : ''),
            say,
        );
    }

    return (
        <div
            ref={row}
            tabIndex={-1}
            className={cx(
                ROW,
                'focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text',
            )}
        >
            <RowLabel id={labelId} name={name} note={note} />
            <div className="flex min-w-0 flex-col gap-2">
                {entering ? (
                    <form
                        onSubmit={(event) => {
                            event.preventDefault();
                            void save();
                        }}
                        className="flex flex-col gap-2 sm:flex-row"
                    >
                        <input
                            ref={field}
                            type="password"
                            name={`${provider}-key`}
                            autoComplete="new-password"
                            autoCapitalize="off"
                            spellCheck={false}
                            aria-label={`${name} API key`}
                            aria-invalid={error === null ? undefined : true}
                            aria-describedby={error === null ? undefined : errorId}
                            placeholder="Paste your key"
                            readOnly={checking}
                            value={value}
                            onChange={(event) => {
                                setValue(event.target.value);
                                setError(null);
                            }}
                            className={cx(FIELD_CLASSES, 'min-w-0 sm:flex-1')}
                        />
                        <div className="flex gap-2">
                            <Button
                                type="submit"
                                loading={checking}
                                disabled={value.trim() === ''}
                                aria-label={`Save ${name} key`}
                            >
                                {checking ? 'Checking' : 'Save'}
                            </Button>
                            {replacing ? (
                                <Button variant="text" disabled={checking} onClick={cancel}>
                                    Cancel
                                </Button>
                            ) : null}
                        </div>
                    </form>
                ) : (
                    <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-3">
                        <div className="flex min-h-9 min-w-0 flex-1 items-center gap-2 text-ui text-secondary">
                            <span aria-hidden="true" className="truncate tracking-[0.15em]">
                                {'\u2022'.repeat(12)} {state.lastFour}
                            </span>
                            <span className="sr-only">{`Key saved, ends in ${state.lastFour ?? ''}`}</span>
                            <span className="inline-flex flex-none items-center gap-1.5 text-text">
                                <Icon name="check" size={14} className="text-secondary" />
                                Saved
                            </span>
                        </div>
                        {asking ? null : (
                            <div className="flex gap-2">
                                <Button aria-label={`Replace ${name} key`} onClick={replace}>
                                    Replace
                                </Button>
                                <Button variant="text" aria-label={`Remove ${name} key`} onClick={ask}>
                                    Remove
                                </Button>
                            </div>
                        )}
                    </div>
                )}
                {checking ? (
                    <p role="status" className="flex items-center gap-2 text-small text-secondary">
                        <Spinner size={12} />
                        {`Checking the key with ${name}`}
                    </p>
                ) : null}
                {asking ? (
                    <div
                        ref={question}
                        tabIndex={-1}
                        role="group"
                        aria-label={`Remove ${name} key?`}
                        className="flex flex-col gap-2 focus-visible:outline-2 focus-visible:outline-accent-text sm:flex-row sm:items-center sm:gap-3"
                    >
                        <p className="flex-1 text-ui">
                            {`Remove this key? The agent stops using ${name} from your next message.`}
                        </p>
                        <div className="flex gap-2">
                            <Button loading={removing} onClick={(event) => void remove(event)}>
                                Remove key
                            </Button>
                            <Button variant="text" disabled={removing} onClick={keep}>
                                Keep it
                            </Button>
                        </div>
                    </div>
                ) : null}
                {error === null ? null : (
                    <p id={errorId} role="alert" className="text-small text-danger">
                        {error}
                    </p>
                )}
            </div>
        </div>
    );
}

/** Settings > AI models. Only mounted when the shared prop `agent` is not null. */
export function AiPane() {
    const page = usePage<SharedProps>();
    const agent = page.props.agent;
    const [ai, setAi] = useState<AiState | null>(() => parseAiState({ props: page.props }));
    const [failure, setFailure] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);
    const [modelError, setModelError] = useState<string | null>(null);
    const list = useModels();
    const [said, say] = useStatus();
    const keys = useAsksForKeys();
    const version = page.version ?? null;
    const missing = keys && ai === null;
    const ready = ai === null ? null : isReady(ai);
    const agentReady = agent?.ready;

    useEffect(() => {
        if (!missing) return;
        let current = true;
        void loadAi(version).then((result) => {
            if (!current) return;
            if (result.ok) setAi(result.body);
            else setFailure(result.message);
        });
        return () => {
            current = false;
        };
    }, [missing, version, attempt]);

    useEffect(() => {
        if (keys && ready !== null && ready !== agentReady) router.replaceProp('agent.ready', ready);
    }, [keys, ready, agentReady]);

    function changed(change: KeyChange) {
        setAi((now) => (now === null ? now : withKeyChange(now, change)));
        router.replaceProp('agent.model', change.model);
        void loadModels({ force: true });
    }

    async function pick(model: Parameters<typeof chooseModel>[0]) {
        setModelError(null);
        const result = await chooseModel(model);
        if (!result.ok) {
            setModelError(result.errors.id ?? result.message);
            return;
        }
        router.replaceProp('agent.model', result.body.model);
    }

    if (missing) {
        return (
            <div className="mt-3 border-t border-hairline pt-5 text-ui text-secondary">
                {failure === null ? (
                    <p role="status" className="flex items-center gap-2">
                        <Spinner />
                        Loading
                    </p>
                ) : (
                    <div className="flex flex-col items-start gap-3">
                        <p className="text-danger">{failure}</p>
                        <Button
                            onClick={() => {
                                setFailure(null);
                                setAttempt((count) => count + 1);
                            }}
                        >
                            Try again
                        </Button>
                    </div>
                )}
            </div>
        );
    }

    return (
        <div>
            <div className="mt-3 flex flex-col gap-3 border-t border-hairline py-4 sm:flex-row sm:items-center sm:gap-4">
                <div className="flex-1">
                    <div className="text-ui font-medium">Default model</div>
                    <div className="mt-0.5 text-small text-secondary">
                        The agent uses it unless you pick another in a chat.
                    </div>
                </div>
                <ModelPicker
                    label="Default model"
                    value={agent?.model ?? null}
                    models={list.models}
                    failed={list.failed}
                    loading={list.loading}
                    unreachable={list.unreachable}
                    onRetry={() => void list.reload()}
                    onPick={(model) => void pick(model)}
                />
            </div>
            {modelError === null ? null : (
                <p role="alert" className="pb-3 text-small text-danger">
                    {modelError}
                </p>
            )}
            {list.unreachable && !list.loading ? (
                <p className="pb-3 text-small text-secondary">The list of models could not be loaded.</p>
            ) : null}

            {keys && ai !== null ? (
                <>
                    <h3 className="mt-6 text-body font-semibold">API keys</h3>
                    <p className="mt-1 text-ui text-secondary">
                        Bring your own keys. Facedive does not charge for AI here.
                    </p>
                    <div className="mt-2 border-t border-hairline">
                        {KEYED.map(({ id, note }) => (
                            <KeyRow
                                key={id}
                                provider={id}
                                note={note}
                                state={
                                    ai.providers.find((entry) => entry.id === id) ?? {
                                        id,
                                        connected: false,
                                        lastFour: null,
                                    }
                                }
                                onChanged={changed}
                                say={say}
                            />
                        ))}
                        {ai.localServer ? (
                            <div className={ROW}>
                                <RowLabel name={PROVIDER_NAMES.local} note="Set up by whoever runs this installation" />
                            </div>
                        ) : null}
                    </div>
                    <div role="status" aria-live="polite" className="sr-only">
                        {said}
                    </div>
                </>
            ) : null}
            <p className="mt-5 text-ui text-secondary">
                Chats, and the tasks and events the agent looks at, are sent to the provider you choose.
            </p>
        </div>
    );
}
