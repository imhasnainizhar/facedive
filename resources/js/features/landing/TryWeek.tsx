import { useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { SelectControl } from '@/components/ui/Select';
import { clock, DEFAULT_TASK_MINUTES } from '@/features/calendar/dates';
import { FIRST_MINUTE, TRY_ITEMS, WEEK } from './sample';
import { useDayDrag } from './useDayDrag';
import { Week } from './week/Week';
import type { WeekItem } from './week/Week';
import { keyed } from './week/sampleWeek';

const HOUR_HEIGHT = 60;
const DAY_OPTIONS = WEEK.map((day, index) => ({ value: String(index), label: day.label }));
const TIME_OPTIONS = Array.from({ length: 33 }, (_, i) => {
    const minute = FIRST_MINUTE + i * 15;
    return { value: String(minute), label: clock(minute) };
});

const field =
    'h-9 rounded-row border border-field bg-transparent text-text focus-visible:outline-2 focus-visible:outline-accent-text pointer-coarse:h-11 max-sm:h-11';
const select = `${field} w-full bg-popover pl-2.5 pr-8 text-ui font-medium`;

export function TryWeek() {
    const [items, setItems] = useState<readonly WeekItem[]>(() => keyed(TRY_ITEMS));
    const [title, setTitle] = useState('');
    const [day, setDay] = useState('2');
    const [start, setStart] = useState(String(14 * 60));
    const [message, setMessage] = useState('');
    const input = useRef<HTMLInputElement>(null);

    function place(dayIndex: number, from: number, to: number, name: string, kind: 'task' | 'event') {
        setItems((all) => [
            ...all.map((item) => ({ ...item, fresh: false })),
            {
                key: `added-${all.length}`,
                day: dayIndex,
                title: name,
                startMinute: from,
                endMinute: to,
                kind,
                tag: null,
                fresh: true,
            },
        ]);
        setTitle('');
        setMessage(`Added “${name}” to ${WEEK[dayIndex]?.label ?? ''}, ${clock(from)}–${clock(to)}. Not saved.`);
    }

    const { column, moving } = useDayDrag({
        hourHeight: HOUR_HEIGHT,
        items,
        onSelect: (dayIndex, from, to) => {
            setDay(String(dayIndex));
            setStart(String(from));
            place(dayIndex, from, to, title.trim() || 'New block', 'event');
        },
        onMove: (moved, times) => {
            setItems((all) => all.map((item) => (item.key === moved.key ? { ...item, ...times, fresh: false } : item)));
            const when = `${WEEK[moved.day]?.label ?? ''}, ${clock(times.startMinute)}–${clock(times.endMinute)}`;
            setMessage(`Moved “${moved.title}” to ${when}. Not saved.`);
        },
    });
    const shown = moving ? items.map((item) => (item.key === moving.key ? { ...item, ...moving } : item)) : items;

    function add(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const name = title.trim();
        if (name === '') {
            setMessage('Write a task first.');
            input.current?.focus();
            return;
        }
        place(Number(day), Number(start), Number(start) + DEFAULT_TASK_MINUTES, name, 'task');
    }

    return (
        <section id="demo" aria-labelledby="demo-title" className="mx-auto w-full max-w-[760px] px-4 pt-32 md:px-8">
            <h2 id="demo-title" className="l-h2 text-balance text-center">
                Try it on one day
            </h2>
            <p className="mx-auto mt-4 max-w-[560px] text-balance text-center text-body text-secondary">
                Drag on empty time to add, drag an item to move it, or write a task and pick when. Nothing here is
                saved.
            </p>
            <div className="l-raised mt-10 rounded-card bg-sidebar p-3 md:p-5">
                <form onSubmit={add} className="flex flex-wrap items-center gap-2">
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
                        className={`${field} min-w-0 flex-[1_1_220px] px-3 text-body placeholder:text-secondary max-sm:basis-full`}
                    />
                    <label htmlFor="demo-day" className="sr-only">
                        Day
                    </label>
                    <span className="inline-flex flex-none max-sm:flex-1">
                        <SelectControl
                            id="demo-day"
                            options={DAY_OPTIONS}
                            value={day}
                            onChange={(event) => setDay(event.target.value)}
                            className={select}
                        />
                    </span>
                    <label htmlFor="demo-time" className="sr-only">
                        Time
                    </label>
                    <span className="inline-flex flex-none max-sm:flex-1">
                        <SelectControl
                            id="demo-time"
                            options={TIME_OPTIONS}
                            value={start}
                            onChange={(event) => setStart(event.target.value)}
                            className={select}
                        />
                    </span>
                    <Button type="submit" className="max-sm:h-11 max-sm:basis-full">
                        Add
                    </Button>
                </form>
                <p role="status" aria-live="polite" className="mx-1 my-3 min-h-5 text-ui text-secondary">
                    {message}
                </p>
                <Week
                    items={shown}
                    days={[Number(day)]}
                    hourHeight={HOUR_HEIGHT}
                    onChooseDay={(chosen) => setDay(String(chosen))}
                    column={(index) => (
                        <div
                            {...column(index)}
                            data-cursor="Drag"
                            aria-hidden="true"
                            className="absolute inset-0 cursor-crosshair touch-manipulation select-none"
                        >
                            <div
                                data-ghost
                                hidden
                                className="pointer-events-none absolute inset-x-0.5 overflow-hidden rounded-row border-[1.5px] border-accent-text bg-selected px-1.5 py-0.5 text-small font-medium"
                            />
                        </div>
                    )}
                />
            </div>
        </section>
    );
}
