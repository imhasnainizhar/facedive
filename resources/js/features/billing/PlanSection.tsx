import type { PlanInfo } from '@/types';
import { PayButton, PaymentClosed } from './PayButton';
import type { PayState } from './PayButton';
import { Section } from './Section';
import { billingApi } from './api';
import { longDate } from './format';
import { remember } from './payment';
import type { Pay } from './usePay';

const PRO_PRICE = 'US$30';
const PRO_INCLUDES =
    'unlimited tasks, AI with US$15 of usage a month, agent runs, memory, MCP, Slack and Google Calendar';

/** `awaited`: an upgrade is paid for and not confirmed yet, so it is not offered again. */
export function PlanSection(props: {
    info: PlanInfo;
    owner: string;
    zone: string;
    awaited: boolean;
    state: PayState;
    pay: Pay;
}) {
    const { info, owner, zone, awaited, state, pay } = props;
    const pro = info.plan === 'pro';
    const manage = (
        <PayButton what="portal" state={state} onClick={() => void pay('portal', 'portal', () => billingApi.portal())}>
            Manage payment on the payment page
        </PayButton>
    );

    return (
        <Section title={pro ? 'Pro' : 'Basic'}>
            {pro ? (
                <>
                    <p className="text-ui">{PRO_PRICE} a month before tax.</p>
                    <p className="text-ui text-secondary">Calendar, {PRO_INCLUDES}.</p>
                    {info.endsAt !== null ? (
                        <p className="text-ui">
                            Pro ends on {longDate(info.endsAt, zone)}. Nothing you made is deleted.
                        </p>
                    ) : info.renewsAt !== null && !info.paymentFailed ? (
                        <p className="text-ui">
                            Renews on {longDate(info.renewsAt, zone)} at {PRO_PRICE} before tax.
                        </p>
                    ) : null}
                    {info.paymentFailed ? (
                        <p className="text-ui text-danger">
                            Your last payment failed. Pro stays on while the payment company tries again. The new
                            month&rsquo;s AI usage starts once it is paid.
                        </p>
                    ) : null}
                    {manage}
                    <p className="text-small text-secondary">
                        Change your card, see invoices or cancel there. If you cancel, Pro lasts until the end of the
                        month you paid for.
                    </p>
                </>
            ) : (
                <>
                    <p className="text-ui">Free. Calendar and 50 new tasks a month, without AI or MCP.</p>
                    <p className="text-ui text-secondary">
                        Pro is {PRO_PRICE} a month before tax: {PRO_INCLUDES}.
                    </p>
                    {!info.paymentsOpen ? (
                        <PaymentClosed />
                    ) : awaited ? null : (
                        <PayButton
                            what="upgrade"
                            state={state}
                            variant="primary"
                            onClick={() =>
                                void pay('upgrade', 'upgrade', billingApi.upgrade, () =>
                                    remember({ owner, kind: 'upgrade', seen: [] }),
                                )
                            }
                        >
                            Upgrade on the payment page
                        </PayButton>
                    )}
                    {info.hasCustomer ? manage : null}
                </>
            )}
        </Section>
    );
}
