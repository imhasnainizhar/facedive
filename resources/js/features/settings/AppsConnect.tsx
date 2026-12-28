import { useId } from 'react';
import { Button } from '@/components/ui/Button';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { cx } from '@/components/ui/cx';
import type { Say } from '@/features/agent/status';
import { isLocalAddress } from '@/features/connect/address';
import { useCopy } from '@/lib/useCopy';

const STEPS: readonly { app: string; steps: readonly string[] }[] = [
    {
        app: 'Claude',
        steps: [
            'Open Settings, then Connectors, and choose to add a custom connector.',
            'Paste the address above and confirm.',
            'Claude opens Facedive. Check the app and the site it returns to, then press Allow.',
        ],
    },
    {
        app: 'ChatGPT',
        steps: [
            'Open Settings, then Apps. Adding an app by its address may need developer mode or a plan that allows it.',
            'Add a custom app and paste the address above.',
            'ChatGPT opens Facedive. Check the app and the site it returns to, then press Allow.',
        ],
    },
];

export function Address({ address, say }: { address: string; say: Say }) {
    const id = useId();
    const { field, copy } = useCopy<HTMLInputElement>(address, 'Address', say);

    return (
        <div className="py-4">
            <label htmlFor={id} className="text-ui font-medium">
                Address
            </label>
            <p className="mt-0.5 text-small text-secondary">Paste this into the app you want to connect.</p>
            <div className="mt-2 flex flex-col gap-2 sm:flex-row">
                <input
                    ref={field}
                    id={id}
                    readOnly
                    value={address}
                    onFocus={(event) => event.currentTarget.select()}
                    spellCheck={false}
                    className={cx(FIELD_CLASSES, 'min-w-0 sm:flex-1')}
                />
                <Button onClick={() => void copy()}>Copy address</Button>
            </div>
            {isLocalAddress(address) ? (
                <p className="mt-2 text-small text-secondary">
                    This address only works on this computer. Claude and ChatGPT reach Facedive from their own servers,
                    so they need an address on the internet.
                </p>
            ) : null}
        </div>
    );
}

export function Steps() {
    return (
        <div className="flex flex-col gap-5 py-4">
            {STEPS.map(({ app, steps }) => (
                <section key={app} aria-label={`Connect ${app}`}>
                    <h3 className="text-ui font-medium">{`In ${app}`}</h3>
                    <ol className="mt-1.5 flex list-decimal flex-col gap-1 pl-5 text-ui text-secondary">
                        {steps.map((step) => (
                            <li key={step}>{step}</li>
                        ))}
                    </ol>
                </section>
            ))}
            <p className="text-small text-secondary">
                These steps follow what each company has published. Menu names change, and we have not yet tried them
                with a real account.
            </p>
        </div>
    );
}
