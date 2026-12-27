import { useEffect, useId, useState } from 'react';
import type { KeyboardEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Icon } from '@/components/ui/Icon';
import { SelectControl } from '@/components/ui/Select';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { isComposing } from '@/features/calendar/ItemPanel';
import type { Model, Provider } from '@/types';
import { PROVIDER_NAMES } from './api';

export const ROW_CLASSES =
    'flex min-h-8 w-full items-center gap-2 rounded-row px-2 text-left text-ui text-text hover:bg-hover focus-visible:bg-selected focus-visible:outline-none active:bg-selected pointer-coarse:min-h-11';

type Props = {
    /** The providers a name can go to. */
    providers: readonly Provider[];
    onUse: (model: Model) => void;
};

/** A button that opens two fields: a model a provider did not list can still be chosen by typing its name. */
export function TypedModelForm({ providers, onUse }: Props) {
    const [typing, setTyping] = useState(false);
    const [provider, setProvider] = useState<Provider | null>(null);
    const [name, setName] = useState('');
    const nameId = useId();
    const chosen = provider !== null && providers.includes(provider) ? provider : providers[0];

    useEffect(() => {
        if (typing) document.getElementById(nameId)?.focus();
    }, [typing, nameId]);

    function use() {
        const id = name.trim();
        if (id === '' || chosen === undefined) return;
        onUse({ provider: chosen, id, name: id });
    }

    if (!typing) {
        return (
            <button data-nav type="button" onClick={() => setTyping(true)} className={ROW_CLASSES}>
                <Icon name="plus" size={16} className="flex-none text-secondary" />
                Use another model
            </button>
        );
    }

    return (
        <TypedModelFields
            nameId={nameId}
            providers={providers}
            provider={chosen}
            name={name}
            onProvider={setProvider}
            onName={setName}
            onUse={use}
        />
    );
}

type FieldsProps = {
    /** The name field's id, so it can be focused once it is on the page. */
    nameId: string;
    providers: readonly Provider[];
    provider: Provider | undefined;
    name: string;
    onProvider: (provider: Provider) => void;
    onName: (name: string) => void;
    onUse: () => void;
};

/** Not a form: this sits inside the message box's and the run's, and a form in a form reloads the page. */
export function TypedModelFields({ nameId, providers, provider, name, onProvider, onName, onUse }: FieldsProps) {
    const providerId = useId();

    function onEnter(event: KeyboardEvent<HTMLInputElement>) {
        if (event.key !== 'Enter') return;
        // Enter would otherwise submit the form around these fields.
        event.preventDefault();
        if (!isComposing(event.nativeEvent)) onUse();
    }

    return (
        <div className="flex flex-col gap-2 p-2">
            <div className="flex flex-col gap-1">
                <label htmlFor={providerId} className="text-small font-medium">
                    Provider
                </label>
                <SelectControl
                    id={providerId}
                    data-nav
                    className={FIELD_CLASSES}
                    value={provider ?? ''}
                    onChange={(event) => {
                        const next = providers.find((each) => each === event.target.value);
                        if (next !== undefined) onProvider(next);
                    }}
                    options={providers.map((each) => ({ value: each, label: PROVIDER_NAMES[each] }))}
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
                    value={name}
                    onChange={(event) => onName(event.target.value)}
                    onKeyDown={onEnter}
                    className={FIELD_CLASSES}
                />
            </div>
            <div>
                <Button data-nav disabled={name.trim() === ''} onClick={onUse}>
                    Use this model
                </Button>
            </div>
        </div>
    );
}
