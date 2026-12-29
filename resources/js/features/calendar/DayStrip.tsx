import { cx } from '@/components/ui';
import { dayOfMonth, shortDate, weekDays, weekdayName } from './dates';
import type { IsoDate } from './dates';

type Props = { weekStart: IsoDate; today: IsoDate; chosen: IsoDate; onChoose: (date: IsoDate) => void };

/** The seven days of the week, to tap one (BH-CAL-09). */
export function DayStrip({ weekStart, today, chosen, onChoose }: Props) {
    return (
        <div role="group" aria-label="Day" className="grid grid-cols-7 pb-1.5">
            {weekDays(weekStart).map((date) => (
                <button
                    key={date}
                    type="button"
                    aria-label={shortDate(date)}
                    aria-pressed={date === chosen}
                    aria-current={date === today ? 'date' : undefined}
                    onClick={() => onChoose(date)}
                    className={cx(
                        'flex min-h-14 flex-col items-center justify-center gap-0.5 rounded-row focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text',
                        date === chosen ? 'bg-selected' : 'hover:bg-hover',
                    )}
                >
                    <span className={cx('text-small', date === chosen ? 'text-text' : 'text-secondary')}>
                        {weekdayName(date)}
                    </span>
                    <span
                        className={cx(
                            'grid size-7 place-items-center text-ui font-medium tabular-nums',
                            date === today && 'rounded-full bg-accent-fill text-accent-on',
                        )}
                    >
                        {dayOfMonth(date)}
                    </span>
                </button>
            ))}
        </div>
    );
}
