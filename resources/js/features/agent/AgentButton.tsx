import type { Ref } from 'react';
import { Icon } from '@/components/ui/Icon';
import { cx } from '@/components/ui/cx';

type Props = { open: boolean; onToggle: () => void; ref: Ref<HTMLButtonElement> };

/** The round button over the calendar and the list that opens and closes the agent (BH-AGT-16). */
export function AgentButton({ open, onToggle, ref }: Props) {
    return (
        <button
            ref={ref}
            type="button"
            aria-label={open ? 'Close agent' : 'Open agent'}
            aria-expanded={open}
            onClick={onToggle}
            className={cx(
                'absolute bottom-6 right-6 z-20 min-[1100px]:in-data-[item-panel]:right-[444px] grid size-11 place-items-center rounded-full bg-popover text-text shadow-float hover:brightness-125',
                'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text',
                // The panel fills a phone, so the button under it would only be a hidden stop for the keyboard.
                open && 'max-md:invisible',
            )}
        >
            <Icon name="sparkles" size={20} />
        </button>
    );
}
