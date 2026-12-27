// Settings > Plan (BH-PLN-20, 23). Only mounted on the platform. Nothing is bought here: every purchase is made on the
// payment company's own page (BR-PLN-05).

import { usePage } from '@inertiajs/react';
import { useEffect, useRef } from 'react';
import { Button } from '@/components/ui/Button';
import { Spinner } from '@/components/ui/Spinner';
import { isValidTimeZone } from '@/features/calendar/zone';
import type { SharedProps } from '@/types';
import { CreditsSection, PurchasesSection } from './CreditsSection';
import { PlanSection } from './PlanSection';
import { ReturnNotice } from './ReturnNotice';
import { UsageSection } from './UsageSection';
import { usePay } from './usePay';
import { usePlan } from './usePlan';
import { useReturn } from './useReturn';

export function PlanPane() {
    const page = usePage<SharedProps>();
    const { user } = page.props;
    const owner = user?.id ?? '';
    const zone = user !== null && isValidTimeZone(user.timezone) ? user.timezone : 'UTC';
    const { info, failure, load, refresh, alive } = usePlan(
        page.version ?? null,
        (page.props as Record<string, unknown>).planSettings,
    );
    const { back, checking, check } = useReturn(owner, page.url, info, refresh);
    const { paying, error, pay } = usePay(alive, (code) => {
        // Reading again brings the way to manage the payment up to date too.
        if (code === 'already_pro' || code === 'other_subscription' || code === 'pro_only') void load();
    });
    const notice = { back, checking, onCheck: () => void check() };
    const refusal = useRef<HTMLParagraphElement>(null);

    // The pressed button was disabled while it asked, so the focus fell to the page: it goes to the answer.
    useEffect(() => {
        if (error !== null) refusal.current?.focus();
    }, [error]);

    if (info === null) {
        return (
            <div>
                <ReturnNotice {...notice} />
                <div className="mt-3 border-t border-hairline pt-5 text-ui text-secondary">
                    {failure === null ? (
                        <p role="status" className="flex items-center gap-2">
                            <Spinner />
                            Loading
                        </p>
                    ) : (
                        <div className="flex flex-col items-start gap-3">
                            <p className="text-danger">{failure}</p>
                            <Button onClick={() => void load()}>Try again</Button>
                        </div>
                    )}
                </div>
            </div>
        );
    }

    const pro = info.plan === 'pro';
    const awaited = back?.state === 'waiting' ? back.kind : null;
    const state = { paying, blocked: paying !== null || back?.state === 'leaving' };

    return (
        <div>
            <ReturnNotice {...notice} />
            {failure === null ? null : (
                <p role="alert" className="mt-3 text-ui text-danger">
                    {failure}
                </p>
            )}
            {error === null ? null : (
                <p
                    ref={refusal}
                    tabIndex={-1}
                    role="alert"
                    className="mt-3 rounded-row text-ui text-danger focus-visible:outline-2 focus-visible:outline-accent-text"
                >
                    {error}
                </p>
            )}
            <div className="mt-3 border-t border-hairline">
                <PlanSection
                    info={info}
                    owner={owner}
                    zone={zone}
                    awaited={awaited === 'upgrade'}
                    state={state}
                    pay={pay}
                />
                {pro ? <UsageSection info={info} /> : null}
                {pro || info.creditMicros !== 0 ? (
                    <CreditsSection info={info} owner={owner} awaited={awaited === 'credits'} state={state} pay={pay} />
                ) : null}
                {info.purchases.length > 0 ? <PurchasesSection purchases={info.purchases} zone={zone} /> : null}
            </div>
        </div>
    );
}
