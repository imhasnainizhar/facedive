import type { IconName } from '@/components/ui/Icon';

export type SettingsSection = 'appearance' | 'account' | 'plan' | 'ai' | 'memory' | 'runs' | 'apps' | 'connections';

export const GROUPS = ['You', 'Agent', 'Connections', 'Plan'] as const;

export type SectionEntry = {
    id: SettingsSection;
    group: (typeof GROUPS)[number];
    label: string;
    icon: IconName;
    line: string;
    words: string;
};

export const SECTIONS: readonly SectionEntry[] = [
    {
        id: 'account',
        group: 'You',
        label: 'Account',
        icon: 'user',
        line: 'Your name, time zone and sign out.',
        words: 'name email time zone timezone sign out log out',
    },
    {
        id: 'appearance',
        group: 'You',
        label: 'Appearance',
        icon: 'palette',
        line: 'How Facedive looks for you.',
        words: 'theme dark accent colour color',
    },
    {
        id: 'ai',
        group: 'Agent',
        label: 'AI models',
        icon: 'cpu',
        line: 'What the agent answers with.',
        words: 'default model api key anthropic claude openai gpt google gemini',
    },
    {
        id: 'memory',
        group: 'Agent',
        label: 'Memory',
        icon: 'book',
        line: 'What Facedive remembers about you.',
        words: 'memories preferences episodes habits learn delete',
    },
    {
        id: 'runs',
        group: 'Agent',
        label: 'Agent runs',
        icon: 'refresh',
        line: 'Work that starts on its own.',
        words: 'routine schedule token claude openai',
    },
    {
        id: 'connections',
        group: 'Connections',
        label: 'Connections',
        icon: 'plug',
        line: 'Services Facedive works with.',
        words: 'google calendar drive slack integration sync daily plan',
    },
    {
        id: 'apps',
        group: 'Connections',
        label: 'Connected apps',
        icon: 'sparkles',
        line: 'Claude and ChatGPT working with Facedive.',
        words: 'claude chatgpt connector mcp address disconnect changes undo schedules',
    },
    {
        id: 'plan',
        group: 'Plan',
        label: 'Plan',
        icon: 'card',
        line: 'Your plan, usage and credit.',
        words: 'billing pro basic payment usage credits',
    },
];

export function sectionOf(url: string): SettingsSection {
    const last = url.split('?')[0]?.split('/').pop();
    return SECTIONS.find(({ id }) => id === last)?.id ?? 'appearance';
}

export function searchSections(sections: readonly SectionEntry[], query: string): readonly SectionEntry[] {
    const wanted = query.trim().toLowerCase();
    if (wanted === '') return sections;
    return sections.filter(({ label, words }) => `${label} ${words}`.toLowerCase().includes(wanted));
}
