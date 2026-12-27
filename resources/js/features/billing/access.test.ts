import { describe, expect, it } from 'vitest';
import { asksForKeys, billingWall, needsPro, sectionShown } from './access';
import { REASON_CODES } from '@/features/runs/api';
import type { SettingsSection } from '@/features/settings/SettingsDialog';
import type { SharedProps } from '@/types';

const ALL: readonly SettingsSection[] = ['appearance', 'account', 'plan', 'ai', 'memory', 'runs', 'apps'];

const agent = { ready: true, model: null, learns: true };
const runs = { powers: [], routines: [] };
const connections = { waiting: 0 };

const on = (mode: SharedProps['mode'], plan: 'basic' | 'pro' | null): SharedProps => ({
    mode,
    user: { id: 'u', name: 'A', email: 'a@example.com', timezone: 'UTC', accent: 'blue', plan },
    // A Basic person is sent no agent; runs and connections come as they are.
    agent: plan === 'basic' ? null : agent,
    runs,
    money: null,
    connections,
    flash: { status: null },
});

const shown = (props: SharedProps) => ALL.filter((section) => sectionShown(section, props));

describe('what Basic, Pro and self-host show', () => {
    it('keeps Memory, Agent runs and Connected apps for Basic, without the AI settings', () => {
        const props = on('platform', 'basic');
        expect(shown(props)).toEqual(['appearance', 'account', 'plan', 'memory', 'runs', 'apps']);
        expect(needsPro(props.mode, props.user?.plan)).toBe(true);
    });

    it('shows Pro everything, and no key rows', () => {
        const props = on('platform', 'pro');
        expect(shown(props)).toEqual(ALL);
        expect(needsPro(props.mode, props.user?.plan)).toBe(false);
        expect(asksForKeys(props.mode)).toBe(false);
    });

    it('shows self-host no plan, and its keys', () => {
        const props = on('self-host', null);
        expect(shown(props)).toEqual(ALL.filter((section) => section !== 'plan'));
        expect(needsPro(props.mode, props.user?.plan)).toBe(false);
        expect(asksForKeys(props.mode)).toBe(true);
    });
});

describe('a billing code or notice becomes one sentence and one button', () => {
    it.each([
        ['pro_only', 'request', 'This is part of Pro.', 'See Pro'],
        ['needs_pro', 'run', 'This run did not start because agent runs are part of Pro.', 'See Pro'],
        ['no_money', 'request', 'There is not enough AI usage or credit left for this.', 'Buy credits'],
        ['no_money', 'run', 'There is not enough AI usage or credit left for this.', 'Buy credits'],
        ['no_money', 'turn', 'The AI usage and credit are used up, so the answer stops here.', 'Buy credits'],
    ] as const)('%s (%s)', (code, where, sentence, button) => {
        expect(billingWall(code, where)).toEqual({ sentence, button });
    });

    it('leaves every other failure to its own words', () => {
        expect(billingWall('no_key', 'turn')).toBeNull();
        expect(billingWall(null)).toBeNull();
    });

    // A code the page does not know makes the whole list of runs unreadable.
    it('reads runs that failed for the plan or the money', () => {
        expect(REASON_CODES).toEqual(expect.arrayContaining(['needs_pro', 'no_money']));
    });
});
