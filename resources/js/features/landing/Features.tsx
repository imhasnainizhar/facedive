import type { PointerEvent, ReactNode } from 'react';
import { BRAND_NAME } from '@/brand';
import { prefersReducedMotion } from '@/lib/motion';
import type { Mode } from '@/types';
import {
    ConnectionsPreview,
    ConnectPreview,
    DragPreview,
    HostPreview,
    MemoryPreview,
    ModelPreview,
    RunsPreview,
    TasksPreview,
    UndoPreview,
    WeekPreview,
} from './FeaturePreviews';

type Feature = { title: string; text: string; preview: ReactNode; wide?: boolean; id?: string };

function features(platform: boolean): readonly Feature[] {
    return [
        {
            title: 'Tasks with a time',
            text: 'Write a task, give it a time, and it lands on your calendar.',
            preview: <TasksPreview />,
            wide: true,
        },
        { title: 'One week', text: 'Tasks, events and agent runs share one calendar.', preview: <WeekPreview /> },
        {
            title: 'Agent runs on a schedule',
            text: 'Put a run on the calendar, once or repeating. It starts by itself and keeps its result.',
            preview: <RunsPreview />,
        },
        platform
            ? {
                  title: 'Choose the model',
                  text: `Pick the model that runs your agent. To use your own key, host ${BRAND_NAME} yourself.`,
                  preview: <ModelPreview platform />,
              }
            : {
                  title: 'Any model, your own key',
                  text: 'Use your Anthropic, OpenAI or Google key, or a local model server.',
                  preview: <ModelPreview platform={false} />,
              },
        {
            title: 'Memory you can edit',
            text: `${BRAND_NAME} remembers how you work. Read it, correct it, delete it, or turn it off.`,
            preview: <MemoryPreview />,
        },
        {
            title: 'Google Calendar and Slack',
            text: 'Google Calendar syncs both ways. In Slack, one command adds a task.',
            preview: <ConnectionsPreview />,
        },
        {
            title: 'Claude and ChatGPT',
            text: `Connect ${BRAND_NAME} and manage your week from a chat. Nothing is shared before you allow it.`,
            preview: <ConnectPreview />,
        },
        {
            title: 'Host it yourself',
            text: `Run ${BRAND_NAME} on your own server with your own model keys. Open source under the MIT licence.`,
            preview: <HostPreview />,
            wide: true,
            id: 'self-host',
        },
        {
            title: 'Drag to set a time',
            text: 'Press on empty time and drag. A new item opens for that stretch.',
            preview: <DragPreview />,
        },
        {
            title: 'Undo what the agent did',
            text: 'Each change says what it did, with Undo beside it.',
            preview: <UndoPreview />,
        },
    ];
}

let frame = 0;

function lean(event: PointerEvent<HTMLElement>) {
    if (event.pointerType !== 'mouse' || prefersReducedMotion()) return;
    const card = event.currentTarget;
    const { clientX, clientY } = event;
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
        const grid = card.offsetParent?.getBoundingClientRect();
        if (!grid) return;
        // The card's resting place: its own rect leans with it, which would move the edge under the pointer.
        const x = clientX - grid.left - card.offsetLeft;
        const y = clientY - grid.top - card.offsetTop;
        card.style.transform = `perspective(900px) rotateX(${(0.5 - y / card.offsetHeight) * 6}deg) rotateY(${(x / card.offsetWidth - 0.5) * 6}deg)`;
        const light = card.querySelector<HTMLElement>('[data-light]');
        if (light) light.style.transform = `translate(${x}px, ${y}px)`;
    });
}

function rest(event: PointerEvent<HTMLElement>) {
    cancelAnimationFrame(frame);
    event.currentTarget.style.transform = '';
}

export function Features({ mode }: { mode: Mode }) {
    const platform = mode === 'platform';

    return (
        <section
            id="features"
            aria-labelledby="features-title"
            className="mx-auto w-full max-w-[1120px] scroll-mt-20 px-4 py-32 md:px-8"
        >
            <h2 id="features-title" className="l-h2 text-balance text-center">
                What is in it
            </h2>
            {platform ? (
                <p className="mx-auto mt-4 max-w-[600px] text-balance text-center text-body text-secondary">
                    Basic is free: the calendar and 50 new tasks a month. The agent, memory and connections come with
                    Pro.
                </p>
            ) : null}
            <div className="relative mt-12 grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
                {features(platform).map((feature) => (
                    <article
                        key={feature.title}
                        id={feature.id}
                        onPointerMove={lean}
                        onPointerLeave={rest}
                        className={`l-card l-raised group relative flex min-w-0 scroll-mt-24 flex-col overflow-hidden rounded-card bg-card p-5 ${feature.wide ? 'sm:col-span-2' : ''}`}
                    >
                        <span data-light aria-hidden="true" className="l-light" />
                        <h3 className="relative text-heading">{feature.title}</h3>
                        <p className="relative mt-2 text-ui text-secondary">{feature.text}</p>
                        <div aria-hidden="true" className="relative mt-auto flex flex-col pt-5 text-ui tabular-nums">
                            {feature.preview}
                        </div>
                    </article>
                ))}
            </div>
        </section>
    );
}
