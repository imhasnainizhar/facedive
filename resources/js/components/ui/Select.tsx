import { useId } from 'react';
import type { ComponentProps } from 'react';
import { cx } from './cx';
import { FIELD_CLASSES } from './TextField';
import { Icon } from './Icon';

export type SelectOption = { value: string; label: string };

type Props = Omit<ComponentProps<'select'>, 'id' | 'children'> & {
    label: string;
    options: readonly SelectOption[];
    error?: string | undefined;
};

/** A labelled native select: the browser's own list keeps it fully usable from a keyboard and on phones. */
export function Select({ label, options, error, className, ...props }: Props) {
    const id = useId();
    const errorId = `${id}-error`;

    return (
        <div className={cx('flex flex-col gap-1.5', className)}>
            <label htmlFor={id} className="text-ui font-medium text-text">
                {label}
            </label>
            <div className="relative">
                <select
                    id={id}
                    {...props}
                    aria-invalid={error ? true : undefined}
                    aria-describedby={error ? errorId : undefined}
                    className={cx(FIELD_CLASSES, 'cursor-pointer appearance-none pr-9 [color-scheme:dark]')}
                >
                    {options.map((option) => (
                        <option key={option.value} value={option.value}>
                            {option.label}
                        </option>
                    ))}
                </select>
                <Icon
                    name="chevron-down"
                    size={16}
                    className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-secondary"
                />
            </div>
            {error ? (
                <p id={errorId} className="text-small text-danger">
                    {error}
                </p>
            ) : null}
        </div>
    );
}
