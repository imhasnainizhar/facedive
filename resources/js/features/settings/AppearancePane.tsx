import { router, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { Icon } from '@/components/ui/Icon';
import { useToast } from '@/components/ui/Toast';
import { cx } from '@/components/ui/cx';
import type { Accent, SharedProps } from '@/types';
import { AppearancePreview } from './AppearancePreview';
import { ACCENTS, accentOfProps, applyAccent } from './accent';
import { patchJson } from './api';
import { ACCENT_NAMES, accentPicker } from './appearance';
import { Card, RowText, SavedMark } from './kit';

export function AppearancePane() {
    const props = usePage<SharedProps>().props;
    const toast = useToast();
    const [selected, setSelected] = useState<Accent>(accentOfProps(props));
    const [saved, setSaved] = useState(false);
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
        if (next !== selected) setSaved(false);
        const outcome = await picker.pick(next);

        if (outcome === 'saved') {
            router.replaceProp('user.accent', picker.confirmed);
            setSaved(true);
        } else if (outcome === 'reverted') {
            toast.show({ message: `Could not save the accent. It is still ${ACCENT_NAMES[picker.confirmed]}.` });
        }
    }

    return (
        <div>
            <Card>
                <div className="flex items-center gap-4 py-4">
                    <div className="flex-1">
                        <RowText label="Theme" help="Dark is the only theme for now." />
                    </div>
                    <span className="text-ui text-secondary">Dark</span>
                </div>
            </Card>

            <Card>
                <div className="py-4">
                    <div className="flex items-start justify-between gap-3">
                        <RowText
                            id="accent-label"
                            label="Accent colour"
                            help="Used for the main button, today, links and focus."
                        />
                        <SavedMark shown={saved} />
                    </div>
                    <div
                        role="group"
                        aria-labelledby="accent-label"
                        className="mt-3 grid grid-cols-4 gap-1 sm:grid-cols-7"
                    >
                        {ACCENTS.map((accent) => (
                            <button
                                key={accent}
                                type="button"
                                aria-pressed={accent === selected}
                                onClick={() => void pick(accent)}
                                className={cx(
                                    'flex min-h-11 flex-col items-center gap-1.5 rounded-row px-1 py-2 text-small font-medium text-text hover:bg-hover active:bg-white/[.12]',
                                    'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text',
                                    accent === selected && 'bg-selected',
                                )}
                            >
                                <span
                                    data-accent={accent}
                                    className="grid size-7 flex-none place-items-center rounded-full bg-accent-fill text-accent-on"
                                >
                                    {accent === selected ? <Icon name="check" size={14} strokeWidth={3.5} /> : null}
                                </span>
                                {ACCENT_NAMES[accent]}
                            </button>
                        ))}
                    </div>
                </div>
            </Card>

            <Card title="Preview">
                <AppearancePreview />
            </Card>
        </div>
    );
}
