import { useContext, useId, useRef, useState } from 'react';
import type { MouseEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Spinner } from '@/components/ui/Spinner';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { cx } from '@/components/ui/cx';
import { PROVIDER_NAMES } from '@/features/agent/api';
import { settledFocus } from '@/features/agent/status';
import type { Say } from '@/features/agent/status';
import type { Provider, ProviderState } from '@/types';
import { removeKey, saveKey } from './aiApi';
import type { KeyChange } from './aiApi';
import { Confirm, useConfirm } from './Confirm';
import { Chip, FOCUS_RING, RowText, SETTING_ROW } from './kit';
import { LeaveGuard, useUnsaved } from './unsaved';

export type KeyedProvider = Exclude<Provider, 'local'>;

type KeyRowProps = {
    provider: KeyedProvider;
    note: string;
    state: ProviderState;
    onChanged: (change: KeyChange) => void;
    say: Say;
};

/** One provider's key. What is typed lives in this component only: it is gone when the section is left. */
export function KeyRow({ provider, note, state, onChanged, say }: KeyRowProps) {
    const name = PROVIDER_NAMES[provider];
    const [replacing, setReplacing] = useState(false);
    const [value, setValue] = useState('');
    const [checking, setChecking] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [removing, setRemoving] = useState(false);
    const errorId = useId();
    const labelId = useId();
    const row = useRef<HTMLDivElement>(null);
    const field = useRef<HTMLInputElement>(null);
    const opener = useRef<HTMLButtonElement>(null);
    const guard = useContext(LeaveGuard);
    const { asking, question, ask, keep, close } = useConfirm(() => opener.current, say);
    const entering = !state.connected || replacing;

    useUnsaved(value.trim() !== '' && !checking, () => {
        setValue('');
        setReplacing(false);
        setError(null);
    });

    async function save() {
        if (value.trim() === '' || checking) return;
        const typed = field.current;
        setChecking(true);
        setError(null);
        const answered = guard?.sending();
        const result = await saveKey(provider, value.trim());
        setChecking(false);
        if (!result.ok) {
            setError(result.errors.key ?? result.message);
            answered?.(false);
            return;
        }
        setValue('');
        setReplacing(false);
        onChanged(result.body);
        answered?.(true);
        // The form is replaced by the saved key.
        if (typed !== null)
            settledFocus(
                typed,
                () => row.current,
                () => `${name} key saved`,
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
        close();
        // Refused: the focus goes back to Remove, and the reason is read from its own alert.
        if (!result.ok) {
            setError(result.errors.key ?? result.message);
            return;
        }
        onChanged(result.body);
        settledFocus(
            pressed,
            () => row.current,
            () => `${name} key removed`,
            say,
        );
    }

    return (
        <div ref={row} tabIndex={-1} className={cx(SETTING_ROW, FOCUS_RING)}>
            <RowText id={labelId} label={name} help={note} />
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
                            <Chip tone="good">Connected</Chip>
                        </div>
                        {asking ? null : (
                            <div className="flex gap-2">
                                <Button aria-label={`Replace ${name} key`} onClick={replace}>
                                    Replace
                                </Button>
                                <Button ref={opener} variant="text" aria-label={`Remove ${name} key`} onClick={ask}>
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
                    <Confirm
                        ref={question}
                        label={`Remove ${name} key?`}
                        question={`Remove this key? The agent stops using ${name} from your next message.`}
                        confirmLabel="Remove key"
                        busy={removing}
                        onConfirm={(event) => void remove(event)}
                        onKeep={keep}
                    />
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
