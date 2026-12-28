import { Icon } from '@/components/ui/Icon';

const DAYS = [
    { name: 'Mon', date: 12 },
    { name: 'Tue', date: 13 },
    { name: 'Wed', date: 14, today: true },
    { name: 'Thu', date: 15 },
    { name: 'Fri', date: 16 },
];

export function AppearancePreview() {
    return (
        <div role="img" aria-label="A small calendar in your accent colour" className="py-4">
            <div aria-hidden="true" className="overflow-hidden rounded-popover bg-page ring-1 ring-hairline">
                <div className="flex items-center justify-between px-3 py-2">
                    <span className="text-small font-semibold">This week</span>
                    <span className="rounded-tag bg-accent-fill px-2.5 py-1 text-small font-medium text-accent-on">
                        New
                    </span>
                </div>
                <div className="grid grid-cols-5 border-b border-hairline text-center text-small text-secondary">
                    {DAYS.map(({ name, date, today }) => (
                        <div key={name} className="flex flex-col items-center gap-0.5 pb-2">
                            {name}
                            <span
                                className={
                                    today === true
                                        ? 'grid size-6 place-items-center rounded-full bg-accent-fill font-semibold tabular-nums text-accent-on'
                                        : 'grid size-6 place-items-center tabular-nums text-text'
                                }
                            >
                                {date}
                            </span>
                        </div>
                    ))}
                </div>
                <div className="relative grid h-24 grid-cols-5 gap-1 p-1 text-small">
                    <span className="col-start-1 mt-2 h-10 truncate rounded-tag bg-tint-blue px-1.5 py-0.5">Plan</span>
                    <span className="col-start-3 mt-1 h-8 truncate rounded-tag bg-tint-purple px-1.5 py-0.5">Call</span>
                    <span className="col-start-4 mt-10 max-sm:col-span-2 flex h-7 items-center gap-1.5 rounded-tag bg-tint-grey px-1.5">
                        <span className="grid size-3.5 flex-none place-items-center rounded-check bg-accent-fill text-accent-on">
                            <Icon name="check" size={10} strokeWidth={3.5} />
                        </span>
                        <span className="truncate">Send</span>
                    </span>
                    <span className="absolute left-2/5 top-14 h-px w-1/5 bg-accent-fill">
                        <span className="absolute -left-1 -top-[3px] size-[7px] rounded-full bg-accent-fill" />
                    </span>
                </div>
                <div className="flex items-center justify-between gap-3 border-t border-hairline px-3 py-2 text-small">
                    <span className="text-accent-text underline underline-offset-2">A link</span>
                    <span className="rounded-row px-2 py-0.5 text-secondary outline-2 outline-accent-text">
                        Focus ring
                    </span>
                </div>
            </div>
        </div>
    );
}
