import { Icon } from '@/components/ui/Icon';
import { iconOf, range, tintOf } from './sample';
import type { SampleItem } from './sample';
import { ChangeLine } from './week/DockPicture';

export function PlanFlyer({ index, day, item }: { index: number; day: string; item: SampleItem }) {
    return (
        <div data-flyer={index} data-motion aria-hidden="true" className="l-flyer">
            <div data-face="card" className="absolute rounded-row bg-popover text-left text-ui shadow-float">
                <ChangeLine icon={iconOf(item)} title={item.title} detail={`Added · ${day} ${range(item)}`} />
            </div>
            <div
                data-face="block"
                className={`absolute overflow-hidden rounded-row px-1.5 py-0.5 text-left text-small font-medium shadow-float ${tintOf(item)}`}
            >
                <span className="flex items-start gap-1">
                    <Icon name={iconOf(item)} size={12} className="mt-0.5 flex-none" />
                    <span className="line-clamp-2 min-w-0">{item.title}</span>
                </span>
                <span className="block truncate font-normal tabular-nums">{range(item)}</span>
            </div>
        </div>
    );
}
