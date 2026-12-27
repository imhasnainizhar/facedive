import { useEffect, useRef } from 'react';
import { Button } from '@/components/ui/Button';
import type { Back } from './useReturn';

export function ReturnNotice({ back, checking, onCheck }: { back: Back; checking: boolean; onCheck: () => void }) {
    const banner = useRef<HTMLDivElement>(null);

    useEffect(() => {
        // The button that asked is gone with the waiting.
        if (back?.state === 'confirmed' && (document.activeElement ?? document.body) === document.body) {
            banner.current?.focus();
        }
    }, [back?.state]);

    return (
        <div
            ref={banner}
            tabIndex={-1}
            role="status"
            className="mt-3 rounded-row outline-none focus-visible:outline-2 focus-visible:outline-accent-text"
        >
            {back === null ? null : (
                <div className="flex flex-col items-start gap-2 rounded-row bg-hover px-3 py-2.5 text-ui">
                    {back.state === 'waiting' ? (
                        <>
                            <p>Your payment is not confirmed yet. This can take a few minutes; do not pay again.</p>
                            <Button loading={checking} onClick={onCheck}>
                                Check again
                            </Button>
                        </>
                    ) : (
                        <p>{TEXTS[back.state]}</p>
                    )}
                </div>
            )}
        </div>
    );
}

const TEXTS = {
    leaving: 'Checking whether anything was paid.',
    confirmed: 'Payment confirmed.',
    nothing: 'You left the payment page. Nothing was bought.',
    unknown: 'You left the payment page.',
};
