import { useState } from 'react';
import { Card } from '@/features/settings/kit';
import type { PlanInfo } from '@/types';
import { PayButton, PaymentClosed } from './PayButton';
import type { PayState } from './PayButton';
import { Row } from './Row';
import { PACKS, billingApi } from './api';
import type { Pack } from './api';
import { dollars, longDate, refundWords } from './format';
import { remember } from './payment';
import type { Pay } from './usePay';

/** `awaited`: credits are paid for and not confirmed yet, so none are offered. */
export function CreditsSection(props: { info: PlanInfo; owner: string; awaited: boolean; state: PayState; pay: Pay }) {
    const { info, owner, awaited, state, pay } = props;
    const [pack, setPack] = useState<Pack>(10);
    const pro = info.plan === 'pro';

    return (
        <Card title="Credits">
            <Row>
                <p className="text-ui tabular-nums">
                    {info.creditMicros < 0 ? `-${dollars(-info.creditMicros)}` : dollars(info.creditMicros)} left
                </p>
                <p className="text-small text-secondary">
                    {pro
                        ? 'Used after the monthly usage. Credits do not expire.'
                        : 'Credits do not expire. They wait until you are on Pro again.'}
                </p>
            </Row>
            {!pro ? null : !info.paymentsOpen ? (
                <Row>
                    <PaymentClosed />
                </Row>
            ) : awaited ? null : (
                <div className="flex flex-col items-start gap-3 py-3">
                    <fieldset disabled={state.blocked}>
                        <legend className="mb-1 text-ui">Buy once, price before tax</legend>
                        <div className="flex flex-wrap gap-1">
                            {PACKS.map((each) => (
                                <label
                                    key={each}
                                    className="flex min-h-8 cursor-pointer items-center gap-2 rounded-row px-2 text-ui tabular-nums hover:bg-hover has-checked:bg-selected pointer-coarse:min-h-11"
                                >
                                    <input
                                        type="radio"
                                        name="credit-pack"
                                        value={each}
                                        checked={pack === each}
                                        onChange={() => setPack(each)}
                                        className="accent-accent-fill focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text"
                                    />
                                    US${each}
                                </label>
                            ))}
                        </div>
                    </fieldset>
                    <PayButton
                        what="credits"
                        state={state}
                        variant="primary"
                        onClick={() =>
                            void pay(
                                'credits',
                                `credits:${pack}`,
                                (key) => billingApi.credits(key, pack),
                                () =>
                                    remember({
                                        owner,
                                        kind: 'credits',
                                        seen: info.purchases.map(({ id }) => id),
                                    }),
                            )
                        }
                    >
                        Buy US${pack} before tax on the payment page
                    </PayButton>
                </div>
            )}
        </Card>
    );
}

export function PurchasesSection({ purchases, zone }: { purchases: PlanInfo['purchases']; zone: string }) {
    return (
        <Card title="Bought">
            <ul className="flex flex-col divide-y divide-hairline">
                {purchases.map((bought) => {
                    const refunded = refundWords(bought.micros, bought.refundedMicros);
                    return (
                        <li key={bought.id} className="flex justify-between gap-3 py-3 text-ui tabular-nums">
                            <span>{longDate(bought.boughtAt, zone)}</span>
                            <span className="flex flex-col items-end">
                                <span>{dollars(bought.micros)} before tax</span>
                                {refunded === null ? null : <span className="text-secondary">{refunded}</span>}
                            </span>
                        </li>
                    );
                })}
            </ul>
        </Card>
    );
}
