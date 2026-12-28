import { cx } from '@/components/ui';

/** Ticks a task done or not done. The box is drawn small; the button around it is the hit area. */
export function TaskCheckbox({
    done,
    title,
    onToggle,
    className,
    boxClassName,
}: {
    done: boolean;
    title: string;
    onToggle: () => void;
    className?: string;
    boxClassName?: string;
}) {
    return (
        <button
            type="button"
            aria-label={`${done ? 'Mark not done' : 'Mark done'}: ${title}`}
            aria-pressed={done}
            data-no-grab
            onClick={(event) => {
                event.stopPropagation();
                onToggle();
            }}
            className={cx(
                'relative z-[2] grid shrink-0 place-items-center rounded-row focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent-text pointer-coarse:size-11',
                className,
            )}
        >
            <span
                aria-hidden="true"
                className={cx(
                    'grid place-items-center rounded-check',
                    done ? 'bg-accent-fill text-accent-on' : 'shadow-[inset_0_0_0_1.5px_rgb(255_255_255/0.65)]',
                    boxClassName ?? 'size-3.5',
                )}
            >
                {done ? (
                    <svg
                        width="10"
                        height="10"
                        viewBox="0 0 16 16"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="2.6"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                    >
                        <path d="m3.5 8.5 3 3 6-7" />
                    </svg>
                ) : null}
            </span>
        </button>
    );
}
