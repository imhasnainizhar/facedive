// BH-PLN-21: what is left of this month's AI use, beside the chat.

import { router, usePage } from '@inertiajs/react';
import { useEffect, useRef } from 'react';
import { Button } from '@/components/ui/Button';
import type { SharedProps } from '@/types';
import { dollars } from './format';

/** Asks for `money` again once an answer, or a try at one, is over: it was paid from there. */
export function useMoneyRefresh(busy: boolean): void {
    const platform = usePage<SharedProps>().props.mode === 'platform';
    const was = useRef(busy);

    useEffect(() => {
        if (platform && was.current && !busy) router.reload({ only: ['money'] });
        was.current = busy;
    }, [platform, busy]);
}

export function MoneyLine({ onBuy }: { onBuy: () => void }) {
    const { money } = usePage<SharedProps>().props;
    if (money === null || money === undefined || money.state === 'ok') return null;
    if (money.state === 'low') {
        return (
            <p className="mx-3.5 mb-1.5 flex-none text-small text-secondary tabular-nums">
                {dollars(money.leftMicros)} of AI usage left.
            </p>
        );
    }
    return (
        <div className="mx-2.5 mb-2 flex flex-none flex-col items-start gap-2 rounded-row bg-hover px-2.5 py-2">
            <p className="text-ui">AI is paused: there is no usage or credit left.</p>
            <Button onClick={onBuy}>Buy credits</Button>
        </div>
    );
}
