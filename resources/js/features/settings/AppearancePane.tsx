import { router, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { Icon } from '@/components/ui/Icon';
import { useToast } from '@/components/ui/Toast';
import { cx } from '@/components/ui/cx';
import type { Accent, SharedProps } from '@/types';
import { ACCENTS, accentOfProps, applyAccent } from './accent';
import { patchJson } from './api';
import { ACCENT_NAMES, accentPicker } from './appearance';

export function AppearancePane() {
    const props = usePage<SharedProps>().props;
    const toast = useToast();
    const [selected, setSelected] = useState<Accent>(accentOfProps(props));
    const [picker] = useState(() =>
        accentPicker({
            initial: selected,
            apply: (accent) => {
                setSelected(accent);
                applyAccent(accent);
            },
            save: async (accent) => (await patchJson('/settings/appearance', { accent })).ok,
        }),
    );

    async function pick(next: Accent) {
        const outcome = await picker.pick(next);

        if (outcome === 'saved') {
            router.replaceProp('user.accent', picker.confirmed);
        } else if (outcome === 'reverted') {
            toast.show({ message: `Could not save the accent. It is still ${ACCENT_NAMES[picker.confirmed]}.` });
        }
    }

    return (
        <div>
            <div className="mt-3 flex items-center gap-4 border-t border-hairline py-3">
                <div className="flex-1">
                    <div className="text-ui font-medium">Theme</div>
                    <div className="mt-0.5 text-small text-secondary">Dark is the only theme for now.</div>
                </div>
                <span className="text-ui text-secondary">Dark</span>
            </div>

            <div className="pb-2 pt-3">
                <div id="accent-label" className="text-ui font-medium">
                    Accent colour
                </div>
                <div className="mt-0.5 text-small text-secondary">
                    Used for the main button, today, links and focus.
                </div>
                <div
                    role="group"
                    aria-labelledby="accent-label"
                    className="-ml-2 mt-2.5 grid grid-cols-3 gap-1 sm:flex sm:flex-wrap"
                >
                    {ACCENTS.map((accent) => (
                        <button
                            key={accent}
                            type="button"
                            aria-pressed={accent === selected}
                            onClick={() => void pick(accent)}
                            className={cx(
                                'inline-flex h-9 items-center gap-2 rounded-row pl-2 pr-3 text-ui font-medium text-text hover:bg-hover active:bg-white/[.12] pointer-coarse:min-h-11',
                                'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text',
                                accent === selected && 'bg-selected',
                            )}
                        >
                            <span
                                data-accent={accent}
                                className="grid size-3.5 flex-none place-items-center rounded-full bg-accent-text"
                            >
                                {accent === selected ? (
                                    <Icon name="check" size={10} strokeWidth={4} className="text-page" />
                                ) : null}
                            </span>
                            {ACCENT_NAMES[accent]}
                        </button>
                    ))}
                </div>
            </div>

            <div className="mt-3 flex flex-wrap items-center gap-5 rounded-panel border border-hairline p-4">
                <span className="flex-[0_0_60px] text-small text-secondary">Sample</span>
                <span className="grid size-7 place-items-center rounded-full bg-accent-fill text-ui font-semibold tabular-nums text-white">
                    29
                </span>
                <span className="inline-flex items-center gap-2 text-ui">
                    <span className="grid size-4 place-items-center rounded-check bg-accent-fill">
                        <Icon name="check" size={11} strokeWidth={3.5} className="text-white" />
                    </span>
                    Task done
                </span>
                <span className="text-ui text-accent-text underline underline-offset-2">A link</span>
                <span className="inline-flex h-7 w-[140px] items-center rounded-row px-2.5 text-ui text-secondary outline-2 -outline-offset-1 outline-accent-text">
                    Focus ring
                </span>
            </div>
        </div>
    );
}
