import { BRAND_NAME } from '@/brand';
import { useNarrow } from './media';
import { CODE_ITEMS, item, TODAY_INDEX } from './sample';
import { AppWindow } from './week/AppWindow';
import { Bubble, ChangeLine, DockPicture } from './week/DockPicture';
import type { WeekItem } from './week/Week';
import { keyed } from './week/sampleWeek';

const REQUEST =
    'Have Claude fix the failing tests tonight, review open pull requests every weekday at 9 and write the release notes on Friday.';

/** 09:00 to 21:00, which holds the working week and tonight's run. */
export const ENDING_HOURS = 12;
/** A working week: the days with code in them. */
const WORKDAYS: readonly number[] = [0, 1, 2, 3, 4];

/** Each card of the chat with the runs it stands for; the runs land in this order. */
const PLANNED = [
    {
        title: 'Review pull requests',
        detail: 'Weekdays 09:00 · Claude',
        runs: [2, 3, 4].map((day) => item(day, 'Review', '09:00', '09:30', 'run')),
    },
    {
        title: 'Fix the failing tests',
        detail: 'Tonight 20:00 · Claude',
        runs: [item(1, 'Fix tests', '20:00', '21:00', 'run')],
    },
    {
        title: 'Write the release notes',
        detail: 'Fri 19:00 · Claude',
        runs: [item(4, 'Release notes', '19:00', '20:00', 'run')],
    },
];

const RUNS = PLANNED.flatMap((plan) => plan.runs);
export const RUN_COUNT = RUNS.length;

/** A card appears with the first of its runs, whose place in the order it is marked with. */
const CARDS = PLANNED.map(({ runs: [first], ...card }) => ({ ...card, arrive: first ? RUNS.indexOf(first) : 0 }));

const ITEMS: readonly WeekItem[] = [
    ...keyed(CODE_ITEMS),
    ...RUNS.map((run, arrive) => ({ ...run, key: `run-${arrive}`, arrive })),
];

/** Asking for runs in the chat is not built yet (BH-APP-07): delete this chip once it is. */
const comingSoon = (
    <span className="whitespace-nowrap rounded-tag bg-tint-grey px-1.5 py-0.5 text-small font-medium">Coming soon</span>
);

export function EndingWindow({ hourHeight }: { hourHeight: number }) {
    const narrow = useNarrow();

    return (
        <AppWindow
            label={`${BRAND_NAME} with coding runs planned on a sample week.`}
            week={{ items: ITEMS, days: narrow ? [TODAY_INDEX] : WORKDAYS, hourHeight, hours: ENDING_HOURS }}
            dock={
                <DockPicture chip={comingSoon} composer={<span className="text-secondary">Ask the agent</span>}>
                    <Bubble>{REQUEST}</Bubble>
                    <p>I planned these runs.</p>
                    <ul className="flex flex-col gap-2">
                        {CARDS.map((card) => (
                            <li key={card.title} data-card={card.arrive} data-motion>
                                <ChangeLine icon="cpu" title={card.title} detail={card.detail} />
                            </li>
                        ))}
                    </ul>
                    <p className="text-secondary">Each run keeps its result on the calendar.</p>
                </DockPicture>
            }
        />
    );
}
