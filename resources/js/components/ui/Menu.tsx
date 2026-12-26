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
    triggerClassName?: string;
};

/** A button that opens a list of actions. Arrow keys move, Enter or Space picks, Escape closes; Tab stays inside. */
export function Menu({ label, trigger, items, align = 'start', triggerClassName }: Props) {
    const [open, setOpen] = useState(false);
    const root = useRef<HTMLDivElement>(null);
    const button = useRef<HTMLButtonElement>(null);
    const rows = useRef<(HTMLButtonElement | null)[]>([]);
    const menuId = useId();

    const enabled = () => rows.current.filter((row): row is HTMLButtonElement => row !== null && !row.disabled);

    function close(returnFocus: boolean) {
        setOpen(false);
        if (returnFocus) button.current?.focus();
    }

    useEffect(() => {
        if (!open) return;
        enabled()[0]?.focus();

        function onPointerDown(event: PointerEvent) {
            if (root.current !== null && !root.current.contains(event.target as Node)) setOpen(false);
        }

        document.addEventListener('pointerdown', onPointerDown);
        return () => document.removeEventListener('pointerdown', onPointerDown);
    }, [open]);

    function onMenuKeyDown(event: KeyboardEvent) {
        const list = enabled();
        const at = list.findIndex((row) => row === document.activeElement);
        const move = (to: number) => {
            event.preventDefault();
            list[(to + list.length) % list.length]?.focus();
        };

        switch (event.key) {
            case 'ArrowDown':
                return move(at + 1);
            case 'ArrowUp':
                return move(at - 1);
            case 'Home':
                return move(0);
            case 'End':
                return move(list.length - 1);
            case 'Tab':
                return move(at + (event.shiftKey ? -1 : 1));
            case 'Escape':
                event.preventDefault();
                event.stopPropagation();
                return close(true);
        }
    }

    return (
        <div ref={root} className="relative inline-block">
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
                    'inline-flex h-8 items-center gap-2 rounded-row px-2 text-ui font-medium text-text hover:bg-hover active:bg-selected aria-expanded:bg-selected pointer-coarse:min-h-11',
                    'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text',
                    triggerClassName,
                )}
            >
                {trigger}
            </button>
            {open ? (
                <div
                    id={menuId}
                    role="menu"
                    aria-label={label}
                    onKeyDown={onMenuKeyDown}
                    className={cx(
                        'absolute z-30 mt-1 min-w-48 rounded-panel bg-popover p-1 shadow-float',
                        align === 'end' ? 'right-0' : 'left-0',
                    )}
                >
                    {items.map((item, index) => (
                        <button
                            key={item.label}
                            ref={(element) => {
                                rows.current[index] = element;
                            }}
                            type="button"
                            role="menuitem"
                            tabIndex={-1}
                            disabled={item.disabled}
                            onClick={() => {
                                close(true);
                                item.onSelect();
                            }}
                            className="flex h-8 w-full items-center gap-2 rounded-row px-2 text-left text-ui text-text hover:bg-hover focus-visible:bg-selected focus-visible:outline-none active:bg-selected disabled:pointer-events-none disabled:opacity-50 pointer-coarse:min-h-11"
                        >
                            {item.icon ? <Icon name={item.icon} size={16} className="text-secondary" /> : null}
                            {item.label}
                        </button>
                    ))}
                </div>
            ) : null}
        </div>
    );
}
