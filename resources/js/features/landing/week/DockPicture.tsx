import type { ReactNode } from 'react';
import { Icon } from '@/components/ui/Icon';
import type { IconName } from '@/components/ui/Icon';

const HEADER_ICONS: readonly IconName[] = ['history', 'float', 'shrink', 'x'];

type Props = { children: ReactNode; composer: ReactNode; chip?: ReactNode };

export function DockPicture({ children, composer, chip }: Props) {
    return (
        <div className="flex min-w-0 flex-col border-hairline bg-popover text-left text-ui max-[959px]:order-first max-[959px]:border-b min-[960px]:w-[300px] min-[960px]:flex-none min-[960px]:border-l xl:w-[320px]">
            <div className="flex h-12 flex-none items-center gap-0.5 pl-3.5 pr-2">
                <Icon name="sparkles" size={16} className="mr-1 flex-none" />
                <span className="font-semibold">Agent</span>
                <span className="ml-2 min-w-0 flex-1">{chip}</span>
                <span aria-hidden="true" className="flex text-secondary">
                    {HEADER_ICONS.map((icon) => (
                        <span key={icon} className="grid size-6 flex-none place-items-center">
                            <Icon name={icon} size={16} />
                        </span>
                    ))}
                </span>
            </div>
            <div className="flex min-h-0 flex-1 flex-col gap-3 px-3.5 pb-3 pt-1">{children}</div>
            <div className="mx-2.5 mb-2.5 flex-none rounded-panel border border-field bg-page">
                <div className="min-h-10 px-3 py-2">{composer}</div>
                <div aria-hidden="true" className="flex items-center gap-2 px-1.5 pb-1.5">
                    <span className="flex h-7 items-center gap-1 px-1.5 font-medium text-secondary">
                        Model
                        <Icon name="chevron-down" size={14} />
                    </span>
                    <span className="flex-1" />
                    <span className="grid size-7 place-items-center rounded-row bg-accent-fill text-accent-on">
                        <Icon name="arrow-up" size={16} />
                    </span>
                </div>
            </div>
        </div>
    );
}

export function Bubble({ children }: { children: ReactNode }) {
    return (
        <p data-sent data-motion className="max-w-[88%] self-end break-words rounded-panel bg-tint-grey px-2.5 py-1.5">
            {children}
        </p>
    );
}

type LineProps = { icon: IconName; title: string; detail: string };

export function ChangeLine({ icon, title, detail }: LineProps) {
    return (
        <span className="flex min-w-0 items-center gap-2 rounded-row bg-hover px-2.5 py-2">
            <Icon name={icon} size={16} className="flex-none text-secondary" />
            <span className="min-w-0 flex-1">
                <span className="block truncate font-medium">{title}</span>
                <span className="block truncate text-small text-secondary">{detail}</span>
            </span>
            <span className="flex flex-none items-center gap-1 text-small font-medium text-secondary">
                <Icon name="undo" size={14} />
                Undo
            </span>
        </span>
    );
}
