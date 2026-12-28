import { useEffect, useId, useRef, useState } from 'react';
import type { KeyboardEvent, ReactNode } from 'react';
import { cx } from './cx';
import { Icon } from './Icon';
import type { IconName } from './Icon';

export type MenuItem = { label: string; onSelect: () => void; icon?: IconName; disabled?: boolean };

type Props = {
    /** What the trigger button is called for screen readers. */
    label: string;
    /** What the trigger button shows. */
    trigger: ReactNode;
    items: readonly MenuItem[];
    align?: 'start' | 'end';
    /** A trigger as wide as its cell and one text line high, for a chip in a grid; colour and padding come from `triggerClassName`. */
    compact?: boolean;
    triggerClassName?: string;
};

/** A button that opens a list of actions. Arrow keys move, Enter or Space picks, Escape closes; Tab stays inside. */
export function Menu({ label, trigger, items, align = 'start', compact = false, triggerClassName }: Props) {
    const [open, setOpen] = useState(false);
    const root = useRef<HTMLDivElement>(null);
    const button = useRef<HTMLButtonElement>(null);
    const rows = useRef<(HTMLButtonElement | null)[]>([]);
    const list = useRef<HTMLDivElement>(null);
    const menuId = useId();

    const enabled = () => rows.current.filter((row): row is HTMLButtonElement => row !== null && !row.disabled);

    function close(returnFocus: boolean) {
        setOpen(false);
        if (returnFocus) button.current?.focus();
    }

    useEffect(() => {
        if (!open) return;
        // With nothing to pick, the list takes the focus, so that Escape still reaches it.
        (enabled()[0] ?? list.current)?.focus({ preventScroll: true });
        list.current?.scrollIntoView({ block: 'nearest' });

        function onPointerDown(event: PointerEvent) {
            if (root.current !== null && !root.current.contains(event.target as Node)) setOpen(false);
        }

        document.addEventListener('pointerdown', onPointerDown);
        return () => document.removeEventListener('pointerdown', onPointerDown);
    }, [open]);

    function onMenuKeyDown(event: KeyboardEvent) {
        const focusable = enabled();
        const at = focusable.findIndex((row) => row === document.activeElement);
        const move = (to: number) => {
            event.preventDefault();
            focusable[(to + focusable.length) % focusable.length]?.focus();
        };

        switch (event.key) {
            case 'ArrowDown':
                return move(at + 1);
            case 'ArrowUp':
                return move(at - 1);
            case 'Home':
                return move(0);
            case 'End':
                return move(focusable.length - 1);
            case 'Tab':
                return move(at + (event.shiftKey ? -1 : 1));
            case 'Escape':
                event.preventDefault();
                event.stopPropagation();
                return close(true);
        }
    }

    return (
        <div ref={root} className={cx('relative', compact ? 'block' : 'inline-block')}>
            <button
                ref={button}
                type="button"
                aria-label={label}
                aria-haspopup="menu"
                aria-expanded={open}
                aria-controls={open ? menuId : undefined}
                onClick={() => setOpen((value) => !value)}
                onKeyDown={(event) => {
                    if (event.key === 'ArrowDown' && !open) {
                        event.preventDefault();
                        setOpen(true);
                    }
                }}
                className={cx(
                    'items-center rounded-row font-medium hover:bg-hover active:bg-selected aria-expanded:bg-selected pointer-coarse:min-h-11',
                    compact
                        ? 'flex h-6 w-full text-small tabular-nums'
                        : 'inline-flex h-8 gap-2 px-2 text-ui text-text',
                    'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text',
                    triggerClassName,
                )}
            >
                {trigger}
            </button>
            {open ? (
                <div
                    ref={list}
                    id={menuId}
                    role="menu"
                    tabIndex={-1}
                    aria-label={label}
                    onKeyDown={onMenuKeyDown}
                    className={cx(
                        'absolute z-30 mt-1 max-h-72 focus-visible:outline-none w-max min-w-48 max-w-[min(18rem,calc(100vw-2rem))] overflow-y-auto rounded-popover bg-popover p-1 shadow-float motion-safe:animate-menu-in',
                        align === 'end' ? 'right-0 origin-top-right' : 'left-0 origin-top-left',
                    )}
                >
                    {items.map((item, index) => (
                        <button
                            key={`${index} ${item.label}`}
                            ref={(element) => {
                                rows.current[index] = element;
                            }}
                            type="button"
                            title={item.label}
                            role="menuitem"
                            tabIndex={-1}
                            disabled={item.disabled}
                            onClick={() => {
                                close(true);
                                item.onSelect();
                            }}
                            className="flex h-8 w-full items-center gap-2 rounded-row px-2 text-left text-ui text-text hover:bg-hover focus-visible:bg-selected focus-visible:outline-none active:bg-selected disabled:pointer-events-none disabled:opacity-50 pointer-coarse:min-h-11"
                        >
                            {item.icon ? (
                                <Icon name={item.icon} size={16} className="flex-none text-secondary" />
                            ) : null}
                            <span className="min-w-0 flex-1 truncate">{item.label}</span>
                        </button>
                    ))}
                </div>
            ) : null}
        </div>
    );
}
