import { Icon } from '@/components/ui/Icon';
import type { IconName } from '@/components/ui/Icon';
import { BRAND_NAME } from '@/brand';

type Feature = {
    id: string;
    icon: IconName;
    title: string;
    text: string;
    /** Not built yet: said so on the card. */
    soon?: boolean;
    /** The grid area on wide screens, as row-start / column-start / row-end / column-end. */
    area: string;
    wide?: boolean;
    htmlId?: string;
    preview?: 'tasks' | 'chat' | 'memory';
};

const FEATURES: readonly Feature[] = [
    {
        id: 'tasks',
        icon: 'check-square',
        title: 'Tasks with a time',
        text: 'Write a task, give it a time, and it lands on your calendar.',
        area: 'min-[901px]:[grid-area:1/1/3/7]',
        wide: true,
        preview: 'tasks',
    },
    {
        id: 'calendar',
        icon: 'calendar',
        title: 'One calendar',
        text: 'Tasks and events share one week, so nothing hides in a list.',
        area: 'min-[901px]:[grid-area:1/7/2/13]',
    },
    {
        id: 'model',
        icon: 'cpu',
        title: 'Any model',
        text: 'Choose the model that runs your agent, and change it any time.',
        soon: true,
        area: 'min-[901px]:[grid-area:2/7/3/13]',
    },
    {
        id: 'connect',
        icon: 'plug',
        title: 'Works in Claude and ChatGPT',
        text: `Connect ${BRAND_NAME} and manage your week from a chat.`,
        soon: true,
        area: 'min-[901px]:[grid-area:3/1/4/7]',
    },
    {
        id: 'slack',
        icon: 'hash',
        title: 'Slack',
        text: 'Capture tasks from a message and get your plan where you work.',
        soon: true,
        area: 'min-[901px]:[grid-area:4/1/5/7]',
    },
    {
        id: 'agent',
        icon: 'sparkles',
        title: 'An agent that plans your week',
        text: 'It suggests time blocks. You accept, change or dismiss them.',
        soon: true,
        area: 'min-[901px]:[grid-area:3/7/5/13]',
        wide: true,
        preview: 'chat',
    },
    {
        id: 'memory',
        icon: 'book',
        title: 'Memory you can edit',
        text: `${BRAND_NAME} remembers how you work. Read it, correct it, delete it.`,
        soon: true,
        area: 'min-[901px]:[grid-area:5/1/7/7]',
        wide: true,
        preview: 'memory',
    },
    {
        id: 'google',
        icon: 'refresh',
        title: 'Google Calendar',
        text: 'Sync both ways, so events and tasks stay in step.',
        soon: true,
        area: 'min-[901px]:[grid-area:5/7/6/13]',
    },
    {
        id: 'host',
        icon: 'server',
        title: 'Host it yourself',
        text: `Run ${BRAND_NAME} on your own server and bring your own model keys.`,
        area: 'min-[901px]:[grid-area:6/7/7/13]',
        htmlId: 'self-host',
    },
];

/** Nine cells, square corners, one shared hairline between them (BR-APP-06). */
export function FeatureGrid() {
    return (
        <section
            id="features"
            aria-labelledby="features-title"
            className="mx-auto w-full max-w-[1440px] px-11 pt-40 max-[999px]:px-4 max-[900px]:pt-28"
        >
            <h2
                id="features-title"
                className="mx-auto max-w-[900px] text-balance text-center text-[clamp(32px,5vw,56px)] font-semibold leading-[1.07] -tracking-[0.03em]"
            >
                Simple on purpose.
            </h2>
            <div className="mt-16 grid grid-cols-1 gap-px rounded-none border border-[#2f2f2f] bg-[#2f2f2f] min-[561px]:grid-cols-2 min-[901px]:grid-cols-12 min-[901px]:grid-rows-[repeat(6,172px)]">
                {FEATURES.map((feature) => (
                    <div
                        key={feature.id}
                        id={feature.htmlId}
                        className={`flex min-h-40 min-w-0 flex-col overflow-hidden rounded-none bg-page p-8 max-[560px]:px-5 max-[560px]:py-6 ${feature.wide ? 'min-[561px]:max-[900px]:col-span-2' : ''} ${feature.area}`}
                    >
                        <span className="mb-3 flex h-5 text-secondary">
                            <Icon name={feature.icon} size={20} />
                        </span>
                        <h3 className="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[18px] font-semibold leading-6 -tracking-[0.01em]">
                            {feature.title}
                            {feature.soon ? (
                                <span className="rounded-tag border border-hairline px-1.5 text-small font-medium tracking-normal text-secondary">
                                    Coming soon
                                </span>
                            ) : null}
                        </h3>
                        <p className="mt-1 text-body text-secondary">{feature.text}</p>
                        {feature.preview === 'tasks' ? <TasksPreview /> : null}
                        {feature.preview === 'chat' ? <ChatPreview /> : null}
                        {feature.preview === 'memory' ? <MemoryPreview /> : null}
                    </div>
                ))}
            </div>
        </section>
    );
}

const previewBox =
    'mt-5 min-h-0 flex-1 overflow-hidden rounded-panel border border-hairline bg-sidebar p-2 text-ui tabular-nums';

function TasksPreview() {
    const rows = [
        { title: 'Call the dentist', when: 'Tue 14:00', done: false },
        { title: 'Pay invoices', when: 'Today 16:00', done: true },
        { title: 'Book the venue', when: 'Wed 10:00', done: false },
        { title: 'Renew passport', when: null, done: false },
    ];

    return (
        <div aria-hidden="true" className={`${previewBox} max-[1279px]:min-[901px]:[&>div:nth-child(4)]:hidden`}>
            {rows.map((row) => (
                <div key={row.title} className="flex h-9 items-center gap-2.5 rounded-row px-2">
                    <span
                        className={`grid h-4 w-4 flex-none place-items-center rounded-check border-[1.5px] ${row.done ? 'border-secondary bg-secondary text-page' : 'border-faint'}`}
                    >
                        {row.done ? <Icon name="check" size={11} strokeWidth={3} /> : null}
                    </span>
                    <span className={`min-w-0 truncate font-medium ${row.done ? 'text-secondary line-through' : ''}`}>
                        {row.title}
                    </span>
                    <span className="flex-1" />
                    {row.when ? (
                        <span className="inline-flex h-6 flex-none items-center gap-1.5 whitespace-nowrap rounded-tag bg-tint-grey px-2 text-small font-medium">
                            <Icon name="calendar" size={12} className="text-[#c9c8c5]" />
                            {row.when}
                        </span>
                    ) : (
                        <span className="inline-flex h-6 flex-none items-center whitespace-nowrap rounded-tag border border-hairline px-2 text-small font-medium text-secondary">
                            No time yet
                        </span>
                    )}
                </div>
            ))}
        </div>
    );
}

function ChatPreview() {
    return (
        <div aria-hidden="true" className={`${previewBox} flex flex-col gap-2 p-3`}>
            <div className="max-w-[88%] self-end rounded-panel bg-tint-grey px-3 py-1.5">
                Plan my week around the dentist on Tuesday.
            </div>
            <div>There is a free block on Tuesday morning. I suggest this:</div>
            <div className="flex items-center gap-1.5 rounded-row border-[1.5px] border-dashed border-accent-text py-2 pl-3 pr-2">
                <div className="flex min-w-0 flex-1 flex-col">
                    <span className="truncate font-medium">Focus: Q1 plan</span>
                    <span className="truncate text-small text-[#c9c8c5]">Tue 10:00–12:00</span>
                </div>
                <span className="flex h-6 items-center rounded-row border border-white/20 px-[7px] text-small font-medium">
                    Accept
                </span>
                <span className="flex h-6 items-center px-[7px] text-small font-medium text-[#c9c8c5]">Dismiss</span>
            </div>
        </div>
    );
}

function MemoryPreview() {
    const rows = [
        { title: 'Deep work before noon', tag: null },
        { title: 'Fridays are for review', tag: 'Edited by you' },
        { title: 'Mondays start at 10:00', tag: null },
        { title: 'Review the week on Sunday', tag: null },
    ];

    return (
        <div aria-hidden="true" className={`${previewBox} max-[1279px]:min-[901px]:[&>div:nth-child(4)]:hidden`}>
            {rows.map((row) => (
                <div key={row.title} className="flex h-9 items-center gap-2.5 rounded-row px-2">
                    <span className="min-w-0 truncate font-medium">{row.title}</span>
                    {row.tag ? (
                        <span className="h-5 flex-none whitespace-nowrap rounded-tag bg-tint-grey px-1.5 text-small leading-5 max-[560px]:hidden">
                            {row.tag}
                        </span>
                    ) : null}
                    <span className="flex-1" />
                    <span className="grid h-6 w-6 flex-none place-items-center text-secondary">
                        <Icon name="more" size={16} />
                    </span>
                </div>
            ))}
        </div>
    );
}
