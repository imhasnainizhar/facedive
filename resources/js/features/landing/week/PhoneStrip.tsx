import { TODAY_INDEX, WEEK } from '../sample';

export function PhoneStrip({ chosen, onChoose }: { chosen: number; onChoose?: (day: number) => void }) {
    return (
        <div className="grid grid-cols-7">
            {WEEK.map((day, index) => {
                const Cell = onChoose ? 'button' : 'div';

                return (
                    <Cell
                        key={day.label}
                        {...(onChoose
                            ? {
                                  type: 'button' as const,
                                  'aria-label': `Show ${day.label}`,
                                  'aria-pressed': index === chosen,
                                  onClick: () => onChoose(index),
                              }
                            : {})}
                        className={`flex h-14 flex-col items-center justify-center gap-0.5 rounded-row focus-visible:outline-2 focus-visible:outline-accent-text ${index === chosen ? 'bg-selected' : ''}`}
                    >
                        <span className={`text-small ${index === chosen ? 'text-text' : 'text-secondary'}`}>
                            {day.name}
                        </span>
                        <span
                            className={`grid size-7 place-items-center text-ui font-medium ${index === TODAY_INDEX ? 'rounded-full bg-accent-fill text-accent-on' : ''}`}
                        >
                            {day.num}
                        </span>
                    </Cell>
                );
            })}
        </div>
    );
}
