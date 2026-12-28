// The part of Settings > Connected apps about work in the person's own app: how to set up the repeating task that asks
// what is due (BH-CON-20), and the schedules apps reported (BR-RUN-08).

import { useId } from 'react';
import { Button } from '@/components/ui/Button';
import type { Say } from '@/features/agent/status';
import { clock, shortDate } from '@/features/calendar/dates';
import { wallAt } from '@/features/calendar/zone';
import { ago } from '@/features/connect/time';
import { cleanName } from '@/lib/text';
import { useCopy } from '@/lib/useCopy';
import type { ListedReport } from '@/types';
import { Card } from './kit';

const TASK_WORDS =
    'Every hour, ask Facedive for due work with take_due_work, do it, then send the result back with finish_work. ' +
    'Carry on until nothing is due. Then tell Facedive about all my scheduled tasks with report_schedules.';

export function RepeatingTask({ say }: { say: Say }) {
    const id = useId();
    const { field, copy } = useCopy<HTMLTextAreaElement>(TASK_WORDS, 'Text', say);

    return (
        <Card
            title="Let your app do planned runs"
            note={
                'A run planned "In my own app" waits until your app asks for it. Set up a repeating task in the app once.'
            }
        >
            <ol className="flex list-decimal flex-col gap-2 py-4 pl-5 text-ui text-secondary">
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
        </Card>
    );
}

type ListProps = { schedules: readonly ListedReport[]; now: number; timeZone: string };

function nextWords(nextAt: string | null, timeZone: string): string {
    if (nextAt === null) return 'No next time given';
    const next = wallAt(Date.parse(nextAt), timeZone);
    return `Next ${shortDate(next.date)}, ${clock(next.minute)}`;
}

export function ReportedSchedules({ schedules, now, timeZone }: ListProps) {
    return (
        <Card
            title="Schedules your apps reported"
            note="This list may not be complete, and it cannot be changed here. Change a schedule in its own app."
        >
            {schedules.length === 0 ? (
                <p className="py-4 text-ui text-secondary">No app has reported any.</p>
            ) : (
                <ul className="divide-y divide-hairline">
                    {schedules.map((schedule) => (
                        <li key={schedule.id} className="py-3">
                            <p className="break-words text-ui font-medium">
                                {cleanName(schedule.name, 'A schedule without a name')}
                            </p>
                            <p className="break-words text-small text-secondary">
                                {`Reported by ${cleanName(schedule.app)} ${ago(schedule.seenAt, now)} · ${cleanName(schedule.runsWhen, 'No time given')} · ${nextWords(schedule.nextAt, timeZone)}`}
                            </p>
                        </li>
                    ))}
                </ul>
            )}
        </Card>
    );
}
