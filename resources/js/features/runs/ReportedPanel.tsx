// A schedule an app reported, in the side panel. It can only be read: it lives in the app (BR-RUN-08).

import { clock, shortDate } from '../calendar/dates';
import { PanelShell } from '../calendar/ItemPanel';
import { wallAt } from '../calendar/zone';
import { cleanName } from '@/lib/text';
import type { Reported } from '@/types';

type Props = { schedule: Reported; timeZone: string; onClose: () => void };

export function ReportedPanel({ schedule, timeZone, onClose }: Props) {
    const app = cleanName(schedule.app);
    const next = wallAt(Date.parse(schedule.nextAt), timeZone);
    const facts = [
        ['Runs', cleanName(schedule.runsWhen, 'No time given')],
        ['Next', `${shortDate(next.date)}, ${clock(next.minute)}`],
    ] as const;

    return (
        <PanelShell label="Reported schedule" onClose={onClose}>
            <div className="flex flex-col gap-4 px-4 pb-8 pt-5 sm:px-8">
                <div>
                    <h2 className="break-words px-2 text-panel-title text-text max-sm:text-heading">
                        {cleanName(schedule.name, 'A schedule without a name')}
                    </h2>
                    <p className="mt-2 break-words px-2 text-ui text-text">{`Reported by ${app}`}</p>
                </div>
                <dl className="flex flex-col">
                    {facts.map(([label, value]) => (
                        <div key={label} className="flex items-start gap-2 py-1">
                            <dt className="w-[112px] shrink-0 px-2 text-ui text-secondary sm:w-[140px]">{label}</dt>
                            <dd className="min-w-0 flex-1 break-words px-2 text-ui text-text">{value}</dd>
                        </div>
                    ))}
                </dl>
                <p className="px-2 text-ui text-secondary">
                    {`This is what ${app} last reported. The list may not be complete, and it cannot be changed here. Change it in ${app}.`}
                </p>
            </div>
        </PanelShell>
    );
}
