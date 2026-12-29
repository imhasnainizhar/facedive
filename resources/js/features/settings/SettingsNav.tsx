import { useId, useState } from 'react';
import type { KeyboardEvent } from 'react';
import { Icon } from '@/components/ui/Icon';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { cx } from '@/components/ui/cx';
import { WaitingMark } from '@/features/connect/WaitingMark';
import { FOCUS_RING } from './kit';
import { GROUPS, searchSections } from './sections';
import type { SectionEntry, SettingsSection } from './sections';

type Props = {
    sections: readonly SectionEntry[];
    current: SettingsSection;
    waiting: number;
    onChoose: (section: SettingsSection) => void;
    onJump: (section: SettingsSection) => void;
    className?: string;
};

export function SettingsNav({ sections, current, waiting, onChoose, onJump, className }: Props) {
    const [query, setQuery] = useState('');
    const id = useId();
    const found = searchSections(sections, query);

    function keys(event: KeyboardEvent<HTMLInputElement>) {
        const first = found[0];
        if (event.key === 'Enter' && first !== undefined && query.trim() !== '') {
            event.preventDefault();
            setQuery('');
            onJump(first.id);
        }
        // The first Escape empties the search; the next one is the dialog's.
        if (event.key === 'Escape' && query !== '') {
            event.preventDefault();
            event.stopPropagation();
            setQuery('');
        }
    }

    return (
        <nav
            aria-label="Settings"
            className={cx(
                'min-h-0 flex-1 flex-col gap-4 overflow-y-auto bg-sidebar p-3 sm:w-60 sm:flex-none',
                className,
            )}
        >
            <div className="max-sm:pr-12">
                <input
                    type="search"
                    aria-label="Search settings"
                    placeholder="Search"
                    autoComplete="off"
                    value={query}
                    onChange={(event) => setQuery(event.target.value)}
                    onKeyDown={keys}
                    className={cx(FIELD_CLASSES, '[color-scheme:dark]')}
                />
            </div>
            {GROUPS.map((group) => {
                const items = found.filter((item) => item.group === group);
                if (items.length === 0) return null;
                return (
                    <div key={group} role="group" aria-labelledby={`${id}-${group}`} className="flex flex-col gap-0.5">
                        <div id={`${id}-${group}`} className="px-2 pb-1 text-small font-medium text-secondary">
                            {group}
                        </div>
                        {items.map((item) => (
                            <button
                                key={item.id}
                                type="button"
                                onClick={() => {
                                    setQuery('');
                                    onChoose(item.id);
                                }}
                                aria-current={item.id === current ? 'page' : undefined}
                                className={cx(
                                    'flex min-h-8 flex-none items-center gap-2 rounded-row px-2 text-left text-ui font-medium hover:bg-hover hover:text-text pointer-coarse:min-h-11',
                                    FOCUS_RING,
                                    item.id === current ? 'bg-selected text-text' : 'text-secondary',
                                )}
                            >
                                <Icon name={item.icon} />
                                <span className="flex-1">{item.label}</span>
                                {item.id === 'apps' && waiting > 0 ? <WaitingMark count={waiting} /> : null}
                                <Icon name="chevron-right" size={14} className="sm:hidden" />
                            </button>
                        ))}
                    </div>
                );
            })}
            <p role="status" className="px-2 text-ui text-secondary">
                {found.length === 0 ? 'No settings match.' : ''}
            </p>
        </nav>
    );
}
