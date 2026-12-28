import { router, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { PROVIDER_NAMES } from '@/features/agent/api';
import { ModelPicker } from '@/features/agent/ModelPicker';
import { loadModels, useModels } from '@/features/agent/models';
import { useAsksForKeys } from '@/features/billing/access';
import { useStatus } from '@/features/agent/status';
import type { SharedProps } from '@/types';
import { chooseModel, isReady, loadAi, parseAiState, withKeyChange } from './aiApi';
import type { AiState, KeyChange } from './aiApi';
import { KeyRow } from './KeyRow';
import type { KeyedProvider } from './KeyRow';
import { PaneLoading } from './PaneLoading';
import { Card, Chip, RowText, SETTING_ROW } from './kit';

const KEYED: readonly { id: KeyedProvider; note: string }[] = [
    { id: 'anthropic', note: 'For Claude models' },
    { id: 'openai', note: 'For GPT models' },
    { id: 'google', note: 'For Gemini models' },
];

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
            <PaneLoading
                failure={failure}
                onRetry={() => {
                    setFailure(null);
                    setAttempt((count) => count + 1);
                }}
            />
        );
    }

    return (
        <div>
            <Card>
                <div className="py-4">
                    <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:gap-4">
                        <div className="flex-1">
                            <RowText
                                label="Default model"
                                help="The agent uses it unless you pick another in a chat."
                            />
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
                        <p role="alert" className="mt-3 text-small text-danger">
                            {modelError}
                        </p>
                    )}
                    {list.unreachable && !list.loading ? (
                        <p className="mt-3 text-small text-secondary">The list of models could not be loaded.</p>
                    ) : null}
                </div>
            </Card>

            {keys && ai !== null ? (
                <>
                    <Card title="API keys" note="Bring your own keys. Facedive does not charge for AI here.">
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
                            <div className={SETTING_ROW}>
                                <RowText label={PROVIDER_NAMES.local} help="Set up by whoever runs this installation" />
                                <div className="flex items-center">
                                    <Chip tone="good">Connected</Chip>
                                </div>
                            </div>
                        ) : null}
                    </Card>
                    <div role="status" aria-live="polite" className="sr-only">
                        {said}
                    </div>
                </>
            ) : null}
            <p className="mt-4 text-small text-secondary">
                Chats, and the tasks and events the agent looks at, are sent to the provider you choose.
            </p>
        </div>
    );
}
