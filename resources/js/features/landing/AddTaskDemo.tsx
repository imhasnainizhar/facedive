import { useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { SelectControl } from '@/components/ui/Select';
import { clock, DEFAULT_TASK_MINUTES } from '@/features/calendar/dates';
import { layoutLanes } from '@/features/calendar/placement';
import { PhoneBlock, PhoneStrip } from './PhoneDay';
import { range, SAMPLE_ITEMS, tintOf, TODAY_INDEX, WEEK } from './sample';
import type { SampleItem } from './sample';
import { useNarrow } from './useNarrow';

const FIRST_MINUTE = 9 * 60;
const HOURS = 9;
const HOUR_HEIGHT = 44;

const DAY_OPTIONS = WEEK.map((day, index) => ({ value: String(index), label: day.label }));
const TIME_OPTIONS = Array.from({ length: 17 }, (_, i) => {
    const minute = FIRST_MINUTE + i * 30;
    return { value: String(minute), label: clock(minute) };
});

type DemoItem = SampleItem & { key: string; fresh: boolean };

const START_ITEMS: readonly DemoItem[] = SAMPLE_ITEMS.map((item, index) => ({
    ...item,
    key: `sample-${index}`,
    fresh: false,
}));

const selectClasses =
    'h-8 w-full rounded-row border border-field bg-selected pl-2.5 pr-8 text-ui font-medium text-text hover:border-white/[.55] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:h-11 max-[560px]:h-11';

/** A working miniature of adding a task with a time: type, pick, Add, and it lands on the week. Nothing is saved. */
export function AddTaskDemo() {
    const [items, setItems] = useState<readonly DemoItem[]>(START_ITEMS);
    const [title, setTitle] = useState('');
    const [day, setDay] = useState('2');
    const [start, setStart] = useState(String(14 * 60));
    const [message, setMessage] = useState('');
    const input = useRef<HTMLInputElement>(null);
    const narrow = useNarrow();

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
                key: `added-${all.length}`,
                day: dayIndex,
                title: name,
                startMinute,
                endMinute: startMinute + DEFAULT_TASK_MINUTES,
                kind: 'task',
                tag: null,
                fresh: true,
            },
        ]);
        setTitle('');
        setMessage(`Added “${name}” to ${WEEK[dayIndex]?.label ?? ''} at ${clock(startMinute)}.`);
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
                    className="h-9 min-w-0 flex-[1_1_220px] rounded-row border border-field bg-transparent px-2 text-body text-text placeholder:text-secondary focus-visible:outline-2 focus-visible:outline-accent-text max-[560px]:h-11 max-[560px]:basis-[calc(100%-34px)]"
                />
                <label htmlFor="demo-day" className="sr-only">
                    Day
                </label>
                <span className="inline-flex flex-none max-[560px]:flex-[1_1_120px]">
                    <SelectControl
                        id="demo-day"
                        options={DAY_OPTIONS}
                        value={day}
                        onChange={(event) => setDay(event.target.value)}
                        className={selectClasses}
                    />
                </span>
                <label htmlFor="demo-time" className="sr-only">
                    Time
                </label>
                <span className="inline-flex flex-none max-[560px]:flex-[1_1_120px]">
                    <SelectControl
                        id="demo-time"
                        options={TIME_OPTIONS}
                        value={start}
                        onChange={(event) => setStart(event.target.value)}
                        className={selectClasses}
                    />
                </span>
                <Button type="submit" className="max-[560px]:h-11 max-[560px]:basis-full">
                    Add
                </Button>
            </form>
            <p role="status" aria-live="polite" className="mx-1 my-3 min-h-5 text-ui text-secondary">
                {message}
            </p>
            <DemoWeek items={items} phone={narrow} day={Number(day)} />
            <p className="mt-3 text-small text-secondary">Sample data. Nothing here is saved.</p>
        </div>
    );
}

/** On a phone the week is the day strip and the chosen day alone, as in the app. */
function DemoWeek({ items, phone, day }: { items: readonly DemoItem[]; phone: boolean; day: number }) {
    const height = HOURS * HOUR_HEIGHT;
    const days = phone ? [day] : WEEK.map((_, index) => index);

    return (
        <div className="overflow-x-auto">
            <div className={phone ? 'flex flex-col' : 'flex min-w-[640px] flex-col'}>
                {phone ? (
                    <PhoneStrip chosen={day} />
                ) : (
                    <div className="flex h-14 items-center">
                        <div className="w-12 flex-none max-[480px]:w-10" />
                        {days.map((index) => (
                            <div
                                key={index}
                                className="flex min-w-0 flex-1 flex-col items-center justify-center gap-0.5"
                            >
                                <span className="text-small font-medium text-secondary">{WEEK[index]?.name}</span>
                                <span
                                    className={`grid h-[26px] w-[26px] place-items-center rounded-full text-ui font-medium tabular-nums ${index === TODAY_INDEX ? 'bg-accent-fill font-semibold text-white' : ''}`}
                                >
                                    {WEEK[index]?.num}
                                </span>
                            </div>
                        ))}
                    </div>
                )}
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
                    {days.map((index) => (
                        <div key={index} className="relative min-w-0 flex-1 border-l border-hairline">
                            {layoutLanes(items.filter((item) => item.day === index)).map((item) => (
                                <DemoBlock key={item.key} item={item} phone={phone} />
                            ))}
                        </div>
                    ))}
                </div>
            </div>
        </div>
    );
}

function DemoBlock({ item, phone }: { item: DemoItem & { lane: number; lanes: number }; phone: boolean }) {
    const top = ((item.startMinute - FIRST_MINUTE) * HOUR_HEIGHT) / 60;
    const height = ((item.endMinute - item.startMinute) * HOUR_HEIGHT) / 60;
    const tall = height >= 40;
    const place = {
        left: `calc(${(item.lane / item.lanes) * 100}% + 3px)`,
        width: `calc(${100 / item.lanes}% - 6px)`,
    };

    if (phone) {
        return (
            <PhoneBlock
                item={item}
                className={item.fresh ? 'animate-[land_0.9s_ease-out_1] motion-reduce:animate-none' : ''}
                style={{ top, height, ...place }}
            />
        );
    }

    return (
        <div
            title={`${item.title}, ${range(item)}`}
            className={`absolute overflow-hidden rounded-row px-1.5 py-[3px] text-small font-medium ${tintOf(item)} ${item.fresh ? 'animate-[land_0.9s_ease-out_1] motion-reduce:animate-none' : ''}`}
            style={{ top, height, ...place }}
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
