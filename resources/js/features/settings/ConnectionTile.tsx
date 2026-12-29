import { useId, useRef, useState } from 'react';
import type { MouseEvent, ReactNode } from 'react';
import { Button, buttonClasses } from '@/components/ui';
import { Icon } from '@/components/ui/Icon';
import type { IconName } from '@/components/ui/Icon';
import { cx } from '@/components/ui/cx';
import { NeedsPro } from '@/features/billing/NeedsPro';
import { settledFocus } from '@/features/agent/status';
import type { Say } from '@/features/agent/status';
import type { Outcome } from '@/lib/http';
import { Confirm, useConfirm } from './Confirm';
import { statusOf, unavailable } from './connectionGate';
import type { Gate } from './connectionGate';
import { CARD, Chip, FOCUS_RING } from './kit';
import type { Tone } from './kit';

type TileProps = {
    name: string;
    note: string;
    icon: IconName;
    status: { tone: Tone; words: string };
    action?: ReactNode;
    children?: ReactNode;
    details?: { label: 'Manage' | 'How it works'; content: ReactNode } | null;
};

const BODY = 'mt-3 flex min-w-0 flex-col items-start gap-2 border-t border-hairline pt-3 text-ui wrap-anywhere';

export function Tile({ name, note, icon, status, action, children, details = null }: TileProps) {
    const [open, setOpen] = useState(false);
    const id = useId();

    return (
        <section aria-label={name} tabIndex={-1} className={cx('mt-4 p-4', CARD, FOCUS_RING)}>
            <div className="flex flex-wrap items-start gap-3">
                <span className="grid size-10 flex-none place-items-center rounded-button bg-hover">
                    <Icon name={icon} />
                </span>
                <div className="min-w-0 flex-1 basis-40">
                    <div className="flex flex-wrap items-center gap-2">
                        <h3 className="text-ui font-medium">{name}</h3>
                        <Chip tone={status.tone}>{status.words}</Chip>
                    </div>
                    <p className="mt-0.5 text-small text-secondary">{note}</p>
                </div>
                {action}
                {details === null ? null : (
                    <Button
                        aria-expanded={open}
                        aria-controls={id}
                        aria-label={`${details.label}: ${name}`}
                        onClick={() => setOpen((was) => !was)}
                    >
                        {details.label}
                    </Button>
                )}
            </div>
            {children ? <div className={BODY}>{children}</div> : null}
            {details === null ? null : (
                <div id={id} hidden={!open}>
                    <div className={BODY}>{details.content}</div>
                </div>
            )}
        </section>
    );
}

type UnconnectedProps = {
    name: string;
    note: string;
    icon: IconName;
    href: string;
    feature: 'google' | 'slack';
    ready: boolean;
    variables: string;
    gate: Gate;
    onPlan: () => void;
};

export function Unconnected(props: UnconnectedProps) {
    const { name, note, icon, href, feature, ready, variables, gate, onPlan } = props;
    const blocked = gate.paused ? null : unavailable(ready, variables, gate);

    return (
        <Tile
            name={name}
            note={note}
            icon={icon}
            status={statusOf({ gate, connected: false, blocked: blocked !== null })}
            action={gate.paused || blocked !== null ? null : <ConnectLink href={href} label="Connect" name={name} />}
        >
            {gate.paused ? <NeedsPro feature={feature} onSeePlan={onPlan} /> : blocked}
        </Tile>
    );
}

/** A visit to the server, which sends the browser on to Google or Slack: not an Inertia visit. */
export function ConnectLink({ href, label, name }: { href: string; label: string; name: string }) {
    return (
        <a href={href} aria-label={`${label} ${name}`} className={buttonClasses({ variant: 'quiet' })}>
            {label}
        </a>
    );
}

type DisconnectProps = { name: string; loses: string; act: () => Promise<Outcome>; say: Say };

/** Disconnecting removes things, so the person is told what and asked once. */
export function Disconnect({ name, loses, act, say }: DisconnectProps) {
    const [working, setWorking] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const opener = useRef<HTMLButtonElement>(null);
    const { asking, question, ask, keep } = useConfirm(() => opener.current, say);

    async function confirm(event: MouseEvent<HTMLElement>) {
        const pressed = event.currentTarget;
        setWorking(true);
        setError(null);
        // The buttons go with the connection; the focus stays on its tile.
        const tile = pressed.closest('section');
        const result = await act();
        if (!result.ok) setError(result.message);
        setWorking(false);
        settledFocus(
            pressed,
            () => tile,
            () => `${name} disconnected`,
            say,
        );
    }

    if (!asking) {
        return (
            <div>
                <Button ref={opener} variant="text" aria-label={`Disconnect ${name}`} onClick={ask}>
                    Disconnect
                </Button>
            </div>
        );
    }

    return (
        <>
            <Confirm
                ref={question}
                label={`Disconnect ${name}?`}
                question={loses}
                confirmLabel="Disconnect"
                busy={working}
                onConfirm={(event) => void confirm(event)}
                onKeep={keep}
                stacked
            />
            {error === null ? null : (
                <p role="alert" className="text-small text-danger">
                    {error}
                </p>
            )}
        </>
    );
}

export function Trouble({ service, href }: { service: string; href: string }) {
    return (
        <>
            <p role="alert" className="text-danger">
                Facedive can no longer reach {service}.
            </p>
            <ConnectLink href={href} label="Connect again" name={service} />
        </>
    );
}
