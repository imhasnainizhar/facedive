import { useId } from 'react';
import { cx } from './cx';
import { Spinner } from './Spinner';

type Props = {
    label: string;
    checked: boolean;
    onChange: (checked: boolean) => void;
    disabled?: boolean;
    loading?: boolean;
    className?: string;
};

/** A labelled on/off control. `role="switch"` on a button, so Space and Enter both flip it. */
export function Switch({ label, checked, onChange, disabled = false, loading = false, className }: Props) {
    const id = useId();
    const inactive = disabled || loading;

    return (
        <div className={cx('flex items-center justify-between gap-4', className)}>
            <span id={id} className="text-ui text-text">
                {label}
            </span>
            <button
                type="button"
                role="switch"
                aria-checked={checked}
                aria-labelledby={id}
                aria-busy={loading || undefined}
                aria-disabled={inactive || undefined}
                disabled={disabled}
                onClick={() => {
                    if (!inactive) onChange(!checked);
                }}
                className={cx(
                    'group relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full transition-colors pointer-coarse:h-7 pointer-coarse:w-12',
                    'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text',
                    checked ? 'bg-accent-fill' : 'bg-white/20 hover:bg-white/30',
                    'active:brightness-90 disabled:cursor-not-allowed disabled:opacity-50 aria-disabled:opacity-50',
                )}
            >
                <span
                    className={cx(
                        'grid h-4 w-4 place-items-center rounded-full transition-transform motion-reduce:transition-none pointer-coarse:h-6 pointer-coarse:w-6',
                        checked
                            ? 'translate-x-[18px] bg-accent-on text-accent-fill pointer-coarse:translate-x-[22px]'
                            : 'translate-x-0.5 bg-white text-accent-on',
                    )}
                >
                    {loading ? <Spinner size={10} /> : null}
                </span>
            </button>
        </div>
    );
}
