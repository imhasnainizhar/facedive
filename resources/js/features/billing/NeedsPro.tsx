import { router } from '@inertiajs/react';
import type { Ref } from 'react';
import { Button } from '@/components/ui/Button';
import { cx } from '@/components/ui/cx';
import type { Wall } from './access';

const SENTENCES = {
    agent: 'The agent is part of Pro.',
    runs: 'Agent runs are part of Pro.',
    apps: 'Connected apps are part of Pro.',
    memory: 'Memory is part of Pro.',
    google: 'Google Calendar is part of Pro.',
    slack: 'Slack is part of Pro.',
    drive: 'Google Drive is part of Pro.',
} as const;

type Props = {
    feature: keyof typeof SENTENCES;
    onSeePlan: () => void;
    buttonRef?: Ref<HTMLButtonElement>;
    className?: string;
};

export function NeedsPro({ feature, onSeePlan, buttonRef, className }: Props) {
    return (
        <div className={cx('flex flex-col items-start gap-3', className)}>
            <p className="text-ui">{SENTENCES[feature]}</p>
            <Button ref={buttonRef} onClick={onSeePlan}>
                See Pro
            </Button>
        </div>
    );
}

/** The plan section, for a place that has no settings dialog of its own to switch. */
export const goToPlan = () => router.visit('/settings/plan');

type NoticeProps = { wall: Wall; onPlan?: (() => void) | undefined; className?: string };

/** A request, answer or run that the plan or the money stopped: not an error, so never styled or read as one. */
export function PlanNotice({ wall, onPlan, className }: NoticeProps) {
    return (
        <div className={cx('flex flex-col items-start gap-2', className)}>
            <p role="status" className="text-ui">
                {wall.sentence}
            </p>
            {onPlan === undefined ? null : <Button onClick={onPlan}>{wall.button}</Button>}
        </div>
    );
}
