import type { ComponentProps, ReactNode } from 'react';
import { Icon } from '@/components/ui/Icon';
import type { IconName } from '@/components/ui/Icon';
import { WEEK_RANGE } from '../sample';
import { Week } from './Week';

const row = 'flex h-8 items-center gap-2 rounded-row px-2 font-medium';
const PERSON = 'Sam';

function Row({ icon, label, current = false }: { icon: IconName; label: string; current?: boolean }) {
    return (
        <span className={`${row} ${current ? 'bg-selected text-text' : 'text-secondary'}`}>
            <Icon name={icon} size={16} />
            {label}
        </span>
    );
}

function Sidebar() {
    return (
        <div aria-hidden="true" className="flex w-48 flex-none flex-col gap-0.5 bg-sidebar p-2 text-ui max-xl:hidden">
            <span className="mb-1.5 flex h-9 items-center gap-2 px-2 font-semibold">
                <span className="grid size-[22px] place-items-center rounded-full bg-tint-grey text-small">
                    {PERSON.slice(0, 1)}
                </span>
                {PERSON}
                <Icon name="chevron-down" size={14} className="text-secondary" />
            </span>
            <Row icon="calendar" label="Calendar" current />
            <Row icon="check-square" label="Tasks" />
            <Row icon="book" label="Memory" />
            <Row icon="sparkles" label="Agent" />
            <span className="flex-1" />
            <Row icon="settings" label="Settings" />
        </div>
    );
}

const BAR_HEIGHT = 64;
const PHONE_BAR_HEIGHT = 92;

const name = 'truncate text-[20px] font-semibold leading-6';
const main = 'flex h-7 flex-none items-center gap-1 rounded-row bg-accent-fill px-2.5 font-medium text-accent-on';

function Switch() {
    return (
        <span className="flex flex-none gap-0.5 rounded-row bg-hover p-0.5 font-medium">
            <span className="flex h-6 items-center rounded-tag bg-selected px-2">Calendar</span>
            <span className="flex h-6 items-center px-2 text-secondary">List</span>
        </span>
    );
}

function Arrows() {
    return (
        <span className="flex flex-none items-center gap-1 font-medium">
            <span className="px-1.5">Today</span>
            <Icon name="chevron-left" size={16} className="text-secondary" />
            <Icon name="chevron-right" size={16} className="text-secondary" />
        </span>
    );
}

function New() {
    return (
        <span className={main}>
            <Icon name="plus" size={14} />
            New
        </span>
    );
}

/** The calendar page's header, one row, or two on a phone (MASTER, Shell). */
function Header({ phone }: { phone: boolean }) {
    return phone ? (
        <div
            className="flex flex-col justify-center gap-2 border-b border-hairline px-2"
            style={{ height: PHONE_BAR_HEIGHT }}
        >
            <div className="flex items-center gap-2">
                <Icon name="list" size={18} className="flex-none text-secondary" />
                <span className={`${name} min-w-0 flex-1`}>Calendar</span>
                <New />
            </div>
            <div className="flex items-center gap-2">
                <span className="min-w-0 flex-1 truncate text-small text-secondary">{WEEK_RANGE}</span>
                <Arrows />
                <Switch />
            </div>
        </div>
    ) : (
        <div className="@container border-b border-hairline" style={{ height: BAR_HEIGHT }}>
            <div className="flex h-full items-center gap-2.5 px-3">
                <span className="flex min-w-0 flex-1 flex-col">
                    <span className={name}>Calendar</span>
                    <span className="truncate text-small text-secondary">{WEEK_RANGE}</span>
                </span>
                <span className="flex flex-none @max-[420px]:hidden">
                    <Switch />
                </span>
                <span className="flex flex-none @max-[520px]:hidden">
                    <Arrows />
                </span>
                <span className="flex-none font-medium text-secondary @max-[640px]:hidden">Plan my week</span>
                <New />
            </div>
        </div>
    );
}

type Props = { label: string; week: ComponentProps<typeof Week>; dock: ReactNode };

export function AppWindow({ label, week, dock }: Props) {
    const phone = week.days.length === 1;

    return (
        <figure
            aria-label={label}
            className="l-window flex flex-col overflow-hidden rounded-card bg-page min-[960px]:flex-row"
        >
            <Sidebar />
            <div aria-hidden="true" className="min-w-0 flex-1">
                <Week
                    {...week}
                    bar={{ height: phone ? PHONE_BAR_HEIGHT : BAR_HEIGHT, content: <Header phone={phone} /> }}
                    className="l-flat"
                />
            </div>
            {dock}
        </figure>
    );
}
