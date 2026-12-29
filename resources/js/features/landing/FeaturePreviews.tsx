import { Icon } from '@/components/ui/Icon';
import type { IconName } from '@/components/ui/Icon';

const line = 'flex h-9 min-w-0 items-center gap-2.5 rounded-row px-2';

function Box() {
    return <span className="size-4 flex-none rounded-check border-[1.5px] border-faint" />;
}

function Tag({ children }: { children: string }) {
    return (
        <span className="ml-auto flex-none whitespace-nowrap rounded-tag bg-tint-grey px-2 py-0.5 text-small font-medium">
            {children}
        </span>
    );
}

function Row({ icon, title, tag }: { icon?: IconName; title: string; tag?: string }) {
    return (
        <span className={line}>
            {icon ? <Icon name={icon} size={16} className="flex-none text-secondary" /> : <Box />}
            <span className="min-w-0 truncate font-medium">{title}</span>
            {tag ? <Tag>{tag}</Tag> : null}
        </span>
    );
}

export function TasksPreview() {
    return (
        <>
            <Row title="Email the printer" tag="Tue 14:00" />
            <Row title="Pay studio rent" tag="Today 16:00" />
            <Row title="Order paper" tag="Wed 10:00" />
            <Row title="Renew the domain" tag="No time yet" />
        </>
    );
}

export function WeekPreview() {
    const days = [
        ['Mon', 'bg-tint-grey mt-1 h-8', 'bg-tint-blue mt-2 h-10'],
        ['Tue', 'bg-tint-grey mt-4 h-6', 'bg-tint-green mt-6 h-8'],
        ['Wed', 'bg-tint-blue mt-2 h-10', 'bg-tint-pink mt-2 h-8'],
        ['Thu', 'bg-tint-pink mt-7 h-10', 'bg-tint-grey mt-3 h-6'],
        ['Fri', 'bg-tint-pink mt-1 h-12', 'bg-tint-grey mt-4 h-8'],
    ] as const;

    return (
        <span className="grid grid-cols-5 gap-1.5">
            {days.map(([name, first, second]) => (
                <span key={name} className="flex flex-col">
                    <span className="text-center text-small text-secondary">{name}</span>
                    <span className={`rounded-tag ${first}`} />
                    <span className={`rounded-tag ${second}`} />
                </span>
            ))}
        </span>
    );
}

export function RunsPreview() {
    return (
        <>
            <Row icon="check" title="Link check" tag="Done" />
            <Row icon="history" title="Price check" tag="Planned" />
            <Row icon="refresh" title="Every weekday at 09:00" />
        </>
    );
}

export function ModelPreview({ platform }: { platform: boolean }) {
    return platform ? (
        <>
            <Row icon="cpu" title="Default model" tag="Your choice" />
            <Row icon="sparkles" title="Another model for one chat" />
        </>
    ) : (
        <>
            <Row icon="check" title="Anthropic key" tag="Saved" />
            <Row icon="plus" title="OpenAI key" />
            <Row icon="plus" title="Google key" />
        </>
    );
}

export function MemoryPreview() {
    return (
        <>
            <Row icon="book" title="Deep work before noon" />
            <Row icon="book" title="Fridays are for review" />
            <Row icon="book" title="Launch on 14 January" />
        </>
    );
}

export function ConnectionsPreview() {
    return (
        <>
            <span className="block truncate rounded-row border border-field px-2 py-1.5 font-mono text-small">
                /facedive buy milk 15:00
            </span>
            <Row title="buy milk" tag="15:00" />
            <Row icon="refresh" title="Design review" tag="Google" />
        </>
    );
}

export function ConnectPreview() {
    return (
        <>
            <span className="block px-2 py-1 font-medium">Claude wants to reach your tasks and events.</span>
            <span className="mt-2 flex gap-2 px-2">
                <span className="flex h-8 items-center rounded-row bg-accent-fill px-3 font-medium text-accent-on">
                    Allow
                </span>
                <span className="flex h-8 items-center rounded-row bg-selected px-3 font-medium">Deny</span>
            </span>
        </>
    );
}

export function DragPreview() {
    return (
        <span className="block border-y border-hairline py-2">
            <span className="block rounded-row border-[1.5px] border-accent-text bg-selected px-2 pb-6 pt-1.5 font-medium">
                14:00–15:30
            </span>
        </span>
    );
}

export function UndoPreview() {
    return (
        <>
            <Row icon="calendar" title="Focus time" tag="Undo" />
            <Row icon="check-square" title="Order paper" tag="Undo" />
        </>
    );
}

export function HostPreview() {
    return (
        <span className="block rounded-row bg-page p-3 font-mono text-small leading-6 text-secondary">
            <span className="block truncate text-text">FACEDIVE_MODE=self-host</span>
            <span className="block truncate">No plans, no billing</span>
            <span className="block truncate">Your server, your keys</span>
        </span>
    );
}
