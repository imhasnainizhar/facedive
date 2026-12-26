// The phone calendar in miniature: the day strip and one day's cards, as the app draws them under the sm width.
import type { CSSProperties } from 'react';
import { range, tintOf, TODAY_INDEX, WEEK } from './sample';
import type { SampleItem } from './sample';

/** The seven days to choose from, with the shown one picked and today in the accent. */
export function PhoneStrip({ chosen }: { chosen: number }) {
    return (
        <div className="grid grid-cols-7">
            {WEEK.map((day, index) => (
                <div
                    key={day.label}
                    className={`flex h-14 flex-col items-center justify-center gap-0.5 rounded-row ${index === chosen ? 'bg-selected' : ''}`}
                >
                    <span className={`text-small ${index === chosen ? 'text-text' : 'text-secondary'}`}>
                        {day.name}
                    </span>
                    <span
                        className={`grid size-7 place-items-center text-ui font-medium ${index === TODAY_INDEX ? 'rounded-full bg-accent-fill text-white' : ''}`}
                    >
                        {day.num}
                    </span>
                </div>
            ))}
        </div>
    );
}

/** A card on a day that has the whole width: the time is always there, beside the title when the card is short. */
export function PhoneBlock({
    item,
    style,
    className = '',
}: {
    item: SampleItem;
    style: CSSProperties;
    className?: string;
}) {
    const height = typeof style.height === 'number' ? style.height : 0;
    const title = (
        <span className="min-w-0 truncate font-medium">
            {item.kind === 'task' ? (
                <span className="mr-1.5 inline-block h-[11px] w-[11px] rounded-check border-[1.5px] border-text/75 align-[-1px]" />
            ) : null}
            {item.title}
        </span>
    );

    return (
        <div
            title={`${item.title}, ${range(item)}`}
            className={`absolute overflow-hidden rounded-row px-1.5 py-[3px] text-small ${tintOf(item)} ${className}`}
            style={style}
        >
            {height >= 44 ? (
                <>
                    <span className="flex">{title}</span>
                    <span className="block truncate tabular-nums">{range(item)}</span>
                </>
            ) : (
                <span className="flex items-baseline justify-between gap-2">
                    {title}
                    <span className="flex-none tabular-nums">{range(item)}</span>
                </span>
            )}
        </div>
    );
}
