// The mark at the front of a run on the calendar and in the list: its state as an icon, then the power as a plain
// letter. The word for the state is in the label of whatever holds the mark.

import { Icon, cx } from '@/components/ui';
import { POWER_MARK, RUN_STATE, isLive } from './state';
import type { Run } from '@/types';

export type RunFace = Pick<Run, 'state' | 'power' | 'stopping'>;

export function RunMark({ run, size = 13, className }: { run: RunFace; size?: number; className?: string }) {
    return (
        <span className={cx('flex shrink-0 items-center gap-1', className)}>
            <Icon
                name={RUN_STATE[run.state].icon}
                size={size}
                // The one motion: a slow fade while the run is live, still for a person who asks for less.
                className={cx('text-text/80', isLive(run.state) && 'animate-pulse motion-reduce:animate-none')}
            />
            <span
                aria-hidden="true"
                className="grid size-4 place-items-center rounded-[4px] bg-white/[.12] text-small font-semibold leading-none text-secondary"
            >
                {POWER_MARK[run.power].letter}
            </span>
        </span>
    );
}
