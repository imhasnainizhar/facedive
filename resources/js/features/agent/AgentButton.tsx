import type { Ref } from 'react';
import { Icon } from '@/components/ui/Icon';
import { cx } from '@/components/ui/cx';
import type { Pill } from './pill';
import './agent.css';

type Props = {
    open: boolean;
    /** Set while the agent is shrunk: the button is then a pill that says how it stands. */
    pill: Pill | null;
    onToggle: () => void;
    ref: Ref<HTMLButtonElement>;
};

const WORDS: Record<Pill['status'], string> = { asked: 'Needs an answer', working: 'Working', idle: 'Agent' };

function nameOf(open: boolean, pill: Pill | null): string {
    if (open) return 'Close agent';
    if (pill === null) return 'Open agent';
    const said = [
        pill.status === 'idle' ? '' : WORDS[pill.status].toLowerCase(),
        pill.unread ? 'new answer' : '',
    ].filter((each) => each !== '');
    return said.length === 0 ? 'Open agent' : `Open agent: ${said.join(', ')}`;
}

/** What a screen reader hears from the pill, as no panel is there to say it. */
function newsOf(pill: Pill | null): string {
    if (pill?.status === 'asked') return 'The agent needs an answer.';
    return pill?.unread ? 'The agent has a new answer.' : '';
}

/** The round button over the calendar and the list that opens and closes the agent (BH-AGT-16). */
export function AgentButton({ open, pill, onToggle, ref }: Props) {
    return (
        <>
            <button
                ref={ref}
                type="button"
                aria-label={nameOf(open, pill)}
                aria-expanded={open}
                onClick={onToggle}
                className={cx(
                    'agent-button absolute bottom-6 right-[var(--agent-right)] z-20 flex h-11 items-center justify-center gap-2 rounded-full shadow-float hover:brightness-125',
                    'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text',
                    pill === null ? 'w-11' : 'px-4 text-ui font-medium',
                    pill?.status === 'asked' ? 'bg-accent-fill text-accent-on' : 'bg-popover text-text',
                    // The panel fills a phone, so the button under it would only be a hidden stop for the keyboard.
                    open && 'max-md:invisible',
                )}
            >
                <Icon name="sparkles" size={20} />
                {pill === null ? null : <span>{WORDS[pill.status]}</span>}
                {pill?.status === 'working' ? (
                    <span aria-hidden className="agent-pulse size-2 rounded-full bg-accent-fill" />
                ) : null}
                {pill?.unread ? (
                    <span aria-hidden className="absolute right-0 top-0 size-2.5 rounded-full bg-accent-fill" />
                ) : null}
            </button>
            <span role="status" className="sr-only">
                {newsOf(pill)}
            </span>
        </>
    );
}
