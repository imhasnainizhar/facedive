// The part of Settings > Connected apps about work in the person's own app: how to set up the repeating task that asks
// what is due (BH-CON-20), and the schedules apps reported (BR-RUN-08).

import { useId, useRef } from 'react';
import { Button } from '@/components/ui/Button';
import type { Say } from '@/features/agent/status';
import { clock, shortDate } from '@/features/calendar/dates';
import { wallAt } from '@/features/calendar/zone';
import { cleanName } from '@/features/connect/consent';
import { ago } from '@/features/connect/time';
import type { ListedReport } from '@/types';

const TASK_WORDS =
    'Every hour, ask Facedive for due work with take_due_work, do it, then send the result back with finish_work. ' +
    'Carry on until nothing is due. Then tell Facedive about all my scheduled tasks with report_schedules.';

export function RepeatingTask({ say }: { say: Say }) {
    const id = useId();
    const field = useRef<HTMLTextAreaElement>(null);

    async function copy() {
        field.current?.select();
        try {
            await navigator.clipboard.writeText(TASK_WORDS);
            say('Text copied');
        } catch {
            say('Text selected. Press Control C or Command C to copy it.');
        }
    }

    return (
        <section aria-labelledby={`${id}-heading`}>
            <h3 id={`${id}-heading`} className="mt-8 text-body font-semibold">
                Let your app do planned runs
            </h3>
            <p className="mt-1 text-ui text-secondary">
                A run planned "In my own app" waits until your app asks for it. Set up a repeating task in the app once.
            </p>
            <ol className="mt-2 flex list-decimal flex-col gap-2 pl-5 text-ui text-secondary">
                <li>Connect the app with the steps above.</li>
                <li>
                    <label htmlFor={id}>
                        In that app, make a task that repeats every hour, and paste these words into it.
                    </label>
                    <textarea
                        ref={field}
                        id={id}
                        readOnly
                        rows={3}
                        value={TASK_WORDS}
                        onFocus={(event) => event.currentTarget.select()}
                        className="mt-2 block w-full resize-none rounded-row border border-field bg-page px-3 py-2 text-ui text-text focus-visible:border-accent-text focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-accent-text [field-sizing:content]"
                    />
                    <Button className="mt-2" onClick={() => void copy()}>
                        Copy text
                    </Button>
                </li>
                <li>
                    Run the task once, and allow the Facedive tools if the app asks. A run that no app asks for within
                    two hours is shown as failed.
                </li>
            </ol>
        </section>
    );
}

type ListProps = { schedules: readonly ListedReport[]; now: number; timeZone: string };

function nextWords(nextAt: string | null, timeZone: string): string {
    if (nextAt === null) return 'No next time given';
    const next = wallAt(Date.parse(nextAt), timeZone);
    return `Next ${shortDate(next.date)}, ${clock(next.minute)}`;
}

export function ReportedSchedules({ schedules, now, timeZone }: ListProps) {
    const id = useId();

    return (
        <section aria-labelledby={id}>
            <h3 id={id} className="mt-8 text-body font-semibold">
                Schedules your apps reported
            </h3>
            <p className="mt-1 text-ui text-secondary">
                This list may not be complete, and it cannot be changed here. Change a schedule in its own app.
            </p>
            {schedules.length === 0 ? (
                <p className="mt-2 border-t border-hairline pt-4 text-ui text-secondary">No app has reported any.</p>
            ) : (
                <ul className="mt-2 border-t border-hairline">
                    {schedules.map((schedule) => (
                        <li key={schedule.id} className="border-b border-hairline py-3">
                            <p className="break-words text-ui font-medium">
                                {cleanName(schedule.name, 'A schedule without a name')}
                            </p>
                            <p className="break-words text-small text-secondary">
                                {`Reported by ${cleanName(schedule.app)} ${ago(schedule.seenAt, now)} · ${schedule.runsWhen} · ${nextWords(schedule.nextAt, timeZone)}`}
                            </p>
                        </li>
                    ))}
                </ul>
            )}
        </section>
    );
}
