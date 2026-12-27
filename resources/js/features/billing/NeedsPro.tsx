import type { Ref } from 'react';
import { Button } from '@/components/ui/Button';
import { cx } from '@/components/ui/cx';

const SENTENCES = {
    agent: 'The agent is part of Pro.',
    runs: 'Agent runs are part of Pro.',
    apps: 'Connected apps are part of Pro.',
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
