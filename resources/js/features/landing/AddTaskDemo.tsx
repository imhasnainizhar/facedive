import { useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { Icon } from '@/components/ui/Icon';
import { clock, range, SAMPLE_ITEMS, TINT_CLASS, TODAY_INDEX, WEEK } from './sample';
import type { SampleItem } from './sample';

const FIRST_MINUTE = 9 * 60;
const HOURS = 9;
const HOUR_HEIGHT = 44;
const TASK_MINUTES = 60;

const DAY_OPTIONS = WEEK.map((day, index) => ({
    value: String(index),
    label: `${day.name} ${day.num} ${index < 4 ? 'Dec' : 'Jan'}`,
}));
const TIME_OPTIONS = Array.from({ length: 17 }, (_, i) => {
    const minute = FIRST_MINUTE + i * 30;
    return { value: String(minute), label: clock(minute) };
});

type DemoItem = SampleItem & { id: string; fresh: boolean };

const START_ITEMS: readonly DemoItem[] = SAMPLE_ITEMS.filter((item) => item.kind !== 'suggestion').map(
    (item, index) => ({
        ...item,
        id: `sample-${index}`,
        fresh: false,
    }),
);

/** Side-by-side lanes for items that overlap in one day. */
function lanes(items: readonly DemoItem[]): { item: DemoItem; lane: number; of: number }[] {
    const sorted = [...items].sort((a, b) => a.startMinute - b.startMinute);
    const placed: { item: DemoItem; lane: number; of: number }[] = [];
    let cluster: typeof placed = [];
    let clusterEnd = -1;

    const close = () => {
        const of = Math.max(1, ...cluster.map((entry) => entry.lane + 1));
        for (const entry of cluster) entry.of = of;
        placed.push(...cluster);
        cluster = [];
    };

    for (const item of sorted) {
        if (cluster.length > 0 && item.startMinute >= clusterEnd) close();
        let lane = 0;
        while (cluster.some((entry) => entry.lane === lane && entry.item.endMinute > item.startMinute)) lane++;
        cluster.push({ item, lane, of: 1 });
        clusterEnd = Math.max(clusterEnd, item.endMinute);
    }
    close();
    return placed;
}

const selectClasses =
    'h-8 cursor-pointer appearance-none rounded-row bg-selected py-0 pl-2.5 pr-7 text-ui font-medium text-text [color-scheme:dark] hover:bg-white/[.13] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:h-11 max-[560px]:h-11 max-[560px]:w-full';

/** A working miniature of adding a task with a time: type, pick, Add, and it lands on the week. Nothing is saved. */
export function AddTaskDemo() {
    const [items, setItems] = useState<readonly DemoItem[]>(START_ITEMS);
    const [title, setTitle] = useState('');
    const [day, setDay] = useState('2');
    const [start, setStart] = useState(String(14 * 60));
    const [message, setMessage] = useState('');
    const input = useRef<HTMLInputElement>(null);

    function add(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const name = title.trim();
        if (name === '') {
            setMessage('Write a task first.');
            input.current?.focus();
            return;
        }
        const startMinute = Number(start);
        const dayIndex = Number(day);
        setItems((all) => [
            ...all.map((item) => ({ ...item, fresh: false })),
            {
                id: `added-${all.length}`,
                day: dayIndex,
                title: name,
                startMinute,
                endMinute: startMinute + TASK_MINUTES,
                kind: 'task',
                tint: 'grey',
                fresh: true,
            },
        ]);
        setTitle('');
        setMessage(`Added “${name}” to ${DAY_OPTIONS[dayIndex]?.label ?? ''} at ${clock(startMinute)}.`);
    }

    return (
        <div className="mx-auto mt-14 max-w-[1040px] rounded-panel border border-hairline bg-sidebar p-5 max-[900px]:p-3">
            <form
                onSubmit={add}
                className="flex flex-wrap items-center gap-2 rounded-panel border border-hairline bg-popover py-2 pl-3 pr-2 max-[560px]:p-2"
            >
                <span aria-hidden="true" className="h-4 w-4 flex-none rounded-check border-[1.5px] border-faint" />
                <label htmlFor="demo-task" className="sr-only">
                    Task
                </label>
                <input
                    ref={input}
                    id="demo-task"
                    type="text"
                    autoComplete="off"
                    placeholder="Write a task"
                    value={title}
                    onChange={(event) => setTitle(event.target.value)}
                    className="h-9 min-w-0 flex-[1_1_220px] rounded-row bg-transparent px-1.5 text-body text-text placeholder:text-secondary focus-visible:outline-2 focus-visible:outline-accent-text max-[560px]:h-11 max-[560px]:basis-[calc(100%-34px)]"
                />
                <label htmlFor="demo-day" className="sr-only">
                    Day
                </label>
                <span className="relative inline-flex flex-none max-[560px]:flex-[1_1_120px]">
                    <select
                        id="demo-day"
                        value={day}
                        onChange={(event) => setDay(event.target.value)}
                        className={selectClasses}
                    >
                        {DAY_OPTIONS.map((option) => (
                            <option key={option.value} value={option.value}>
                                {option.label}
                            </option>
                        ))}
                    </select>
                    <Icon
                        name="chevron-down"
                        size={14}
                        className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-secondary"
                    />
                </span>
                <label htmlFor="demo-time" className="sr-only">
                    Time
                </label>
                <span className="relative inline-flex flex-none max-[560px]:flex-[1_1_120px]">
                    <select
                        id="demo-time"
                        value={start}
                        onChange={(event) => setStart(event.target.value)}
                        className={selectClasses}
                    >
                        {TIME_OPTIONS.map((option) => (
                            <option key={option.value} value={option.value}>
                                {option.label}
                            </option>
                        ))}
                    </select>
                    <Icon
                        name="chevron-down"
                        size={14}
                        className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-secondary"
                    />
                </span>
                <button
                    type="submit"
                    className="inline-flex h-8 items-center justify-center rounded-row bg-text px-3 text-ui font-medium text-page hover:bg-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text active:bg-secondary pointer-coarse:h-11 max-[560px]:h-11 max-[560px]:basis-full"
                >
                    Add
                </button>
            </form>
            <p role="status" aria-live="polite" className="mx-1 my-3 min-h-5 text-ui text-secondary">
                {message}
            </p>
            <WeekGrid items={items} />
            <p className="mt-3 text-small text-secondary">Sample data. Nothing here is saved.</p>
        </div>
    );
}

function WeekGrid({ items }: { items: readonly DemoItem[] }) {
    const height = HOURS * HOUR_HEIGHT;

    return (
        <div className="overflow-x-auto">
            <div className="flex min-w-[640px] flex-col">
                <div className="flex h-14 items-center">
                    <div className="w-12 flex-none max-[480px]:w-10" />
                    {WEEK.map((d, index) => (
                        <div key={d.name} className="flex min-w-0 flex-1 flex-col items-center justify-center gap-0.5">
                            <span className="text-small font-medium text-secondary">{d.name}</span>
                            <span
                                className={`grid h-[26px] w-[26px] place-items-center rounded-full text-ui font-medium tabular-nums ${index === TODAY_INDEX ? 'bg-accent-fill font-semibold text-white' : ''}`}
                            >
                                {d.num}
                            </span>
                        </div>
                    ))}
                </div>
                <div className="relative flex border-t border-hairline" style={{ height: height + 1 }}>
                    <div className="relative w-12 flex-none max-[480px]:w-10">
                        {Array.from({ length: HOURS - 1 }, (_, i) => (
                            <span
                                key={i}
                                className="absolute right-2 whitespace-nowrap text-small tabular-nums text-secondary"
                                style={{ top: (i + 1) * HOUR_HEIGHT - 8 }}
                            >
                                {clock(FIRST_MINUTE + (i + 1) * 60)}
                            </span>
                        ))}
                    </div>
                    <div className="pointer-events-none absolute inset-y-0 right-0 left-12 max-[480px]:left-10">
                        {Array.from({ length: HOURS - 1 }, (_, i) => (
                            <i
                                key={i}
                                className="absolute inset-x-0 h-px bg-hairline"
                                style={{ top: (i + 1) * HOUR_HEIGHT }}
                            />
                        ))}
                    </div>
                    {WEEK.map((d, index) => (
                        <div key={d.name} className="relative min-w-0 flex-1 border-l border-hairline">
                            {lanes(items.filter((item) => item.day === index)).map(({ item, lane, of }) => (
                                <DemoBlock key={item.id} item={item} lane={lane} of={of} />
                            ))}
                        </div>
                    ))}
                </div>
            </div>
        </div>
    );
}

function DemoBlock({ item, lane, of }: { item: DemoItem; lane: number; of: number }) {
    const top = ((item.startMinute - FIRST_MINUTE) * HOUR_HEIGHT) / 60;
    const height = ((item.endMinute - item.startMinute) * HOUR_HEIGHT) / 60;
    const tall = height >= 40;

    return (
        <div
            title={`${item.title}, ${range(item)}`}
            className={`absolute overflow-hidden rounded-row px-1.5 py-[3px] text-small font-medium ${TINT_CLASS[item.tint]} ${item.fresh ? 'animate-[land_0.9s_ease-out_1] motion-reduce:animate-none' : ''}`}
            style={{ top, height, left: `calc(${(lane / of) * 100}% + 3px)`, width: `calc(${100 / of}% - 6px)` }}
        >
            <span className="block truncate">
                {item.kind === 'task' ? (
                    <span className="mr-1.5 inline-block h-[11px] w-[11px] rounded-check border-[1.5px] border-text/75 align-[-1px]" />
                ) : null}
                {item.title}
            </span>
            {tall ? <span className="block truncate font-normal">{range(item)}</span> : null}
        </div>
    );
}
