import { Icon } from '@/components/ui/Icon';
import { range, tintOf } from '../sample';
import type { SampleItem } from '../sample';

export type Placed = SampleItem & { key: string; lane: number; lanes: number; fresh?: boolean; arrive?: number };

type Props = { item: Placed; firstMinute: number; hourHeight: number; wide: boolean };

export function Block({ item, firstMinute, hourHeight, wide }: Props) {
    const top = ((item.startMinute - firstMinute) * hourHeight) / 60;
    const height = ((item.endMinute - item.startMinute) * hourHeight) / 60;
    const tall = height >= 36;
    const roomy = height >= 54;

    return (
        <div
            data-item={item.key}
            data-arrive={item.arrive}
            data-motion={item.arrive === undefined ? undefined : ''}
            title={`${item.title}, ${range(item)}`}
            className={`@container absolute overflow-hidden rounded-row px-1.5 text-small font-medium ${height < 24 ? 'py-px leading-[14px]' : 'py-0.5'} ${tintOf(item)} ${item.fresh ? 'l-land' : ''}`}
            style={{
                top: top + 1,
                height: height - 2,
                left: `calc(${(item.lane / item.lanes) * 100}% + 2px)`,
                width: `calc(${100 / item.lanes}% - 4px)`,
            }}
        >
            <span className="flex min-w-0 items-start gap-1">
                {item.kind === 'task' ? (
                    <span className="mt-0.5 size-[11px] flex-none rounded-check border-[1.5px] border-text/75" />
                ) : null}
                {item.kind === 'run' ? <RunMark done={item.done === true} /> : null}
                <span className={`min-w-0 ${roomy ? 'line-clamp-2 text-ellipsis' : 'truncate'}`}>{item.title}</span>
                {wide && !tall ? <span className="ml-auto flex-none tabular-nums">{range(item)}</span> : null}
            </span>
            {tall ? (
                <span className="block truncate font-normal tabular-nums @max-[76px]:hidden">{range(item)}</span>
            ) : null}
            {item.arrive === undefined ? null : <i data-glow data-motion className="l-glow" />}
        </div>
    );
}

function RunMark({ done }: { done: boolean }) {
    return (
        <span className="flex flex-none items-center gap-1">
            <Icon name={done ? 'check' : 'history'} size={12} />
            <span className="grid size-3.5 place-items-center rounded-check bg-text/[.14] text-[12px] leading-none @max-[100px]:hidden">
                C
            </span>
        </span>
    );
}
