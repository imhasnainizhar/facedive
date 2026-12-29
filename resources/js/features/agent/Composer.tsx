// The message box with its model button, the character count and Send or Stop (BH-AGT-16 to 18).

import { useId, useRef } from 'react';
import type { KeyboardEvent, RefObject } from 'react';
import { Icon } from '@/components/ui/Icon';
import { Spinner } from '@/components/ui/Spinner';
import { cx } from '@/components/ui/cx';
import { entersMessage, stopIsLive } from './sendingRules';
import { ModelPicker } from './ModelPicker';
import { useModels } from './models';
import { isBusy } from './store';
import type { Agent } from './store';

const MAX_LENGTH = 4000;
const COUNT_SHOWN_FROM_LENGTH = 3600;

export const ICON_BUTTON =
    'grid size-7 flex-none place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text aria-pressed:bg-selected aria-pressed:text-text pointer-coarse:size-11';

/** Why Send does nothing, in words; empty when it works. */
function whySendIsOff({ over, empty, sending }: { over: boolean; empty: boolean; sending: boolean }): string {
    if (over) return 'The message is too long to send.';
    if (empty) return 'Write a message to send.';
    return sending ? 'Sending your message.' : '';
}

type Props = { agent: Agent; inputRef: RefObject<HTMLTextAreaElement | null> };

export function Composer({ agent, inputRef }: Props) {
    const models = useModels();
    const sentAt = useRef<number | null>(null);
    const reasonId = useId();
    const countId = useId();
    const busy = isBusy(agent);
    const length = agent.draft.trim().length;
    const over = length > MAX_LENGTH;
    const ready = agent.canSend && !over;
    const counted = length >= COUNT_SHOWN_FROM_LENGTH;

    function submit() {
        if (!ready) return;
        sentAt.current = performance.now();
        void agent.send();
    }

    function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
        if (!entersMessage(event.nativeEvent)) return;
        event.preventDefault();
        submit();
    }

    return (
        <form
            onSubmit={(event) => {
                event.preventDefault();
                submit();
            }}
            className="mx-2.5 mb-2.5 flex-none rounded-panel border border-field bg-page focus-within:border-accent-text"
        >
            <textarea
                ref={inputRef}
                rows={1}
                aria-label="Message the agent"
                aria-describedby={counted ? countId : undefined}
                placeholder="Ask the agent"
                autoComplete="off"
                value={agent.draft}
                onChange={(event) => agent.setDraft(event.target.value)}
                onKeyDown={onKeyDown}
                className="block max-h-32 min-h-10 w-full resize-none rounded-t-panel bg-transparent px-3 py-2 text-ui text-text [field-sizing:content] placeholder:text-secondary focus-visible:outline-none pointer-coarse:min-h-11"
            />
            <div className="flex items-center gap-2 px-1.5 pb-1.5">
                <ModelPicker
                    compact
                    up
                    label="Model"
                    value={agent.model}
                    models={models.models}
                    failed={models.failed}
                    loading={models.loading}
                    unreachable={models.unreachable}
                    onRetry={() => void models.reload()}
                    onPick={agent.setModel}
                />
                <span className="flex-1" />
                {counted ? (
                    <span id={countId} className={cx('flex-none text-small tabular-nums', over && 'text-danger')}>
                        <span aria-hidden className={over ? undefined : 'text-secondary'}>
                            {length.toLocaleString('en')} / {MAX_LENGTH.toLocaleString('en')}
                        </span>
                        <span className="sr-only">
                            {length} of {MAX_LENGTH} characters
                        </span>
                    </span>
                ) : null}
                <span role="status" className="sr-only">
                    {over ? `${length - MAX_LENGTH} characters over the limit.` : ''}
                </span>
                <span id={reasonId} className="sr-only">
                    {ready || busy ? '' : whySendIsOff({ over, empty: length === 0, sending: agent.sending })}
                </span>
                {busy ? (
                    <button
                        type="button"
                        aria-label="Stop"
                        onClick={() => {
                            if (stopIsLive(sentAt.current, performance.now())) void agent.stop();
                        }}
                        className={cx(ICON_BUTTON, 'bg-selected text-text')}
                    >
                        <Icon name="stop" size={14} />
                    </button>
                ) : (
                    <button
                        type="submit"
                        aria-label="Send"
                        aria-disabled={!ready}
                        aria-describedby={ready ? undefined : reasonId}
                        className={cx(
                            ICON_BUTTON,
                            ready && 'bg-accent-fill text-accent-on hover:bg-accent-fill hover:text-accent-on',
                        )}
                    >
                        {agent.sending ? <Spinner /> : <Icon name="arrow-up" size={16} />}
                    </button>
                )}
            </div>
        </form>
    );
}
