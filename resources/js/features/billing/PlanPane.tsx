// Settings > Plan (BH-PLN-20, 23). Only mounted on the platform. Nothing is bought here: every purchase is made on the
// payment company's own page (BR-PLN-05).

import { router, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Button } from '@/components/ui/Button';
import { Spinner } from '@/components/ui/Spinner';
import { newKey } from '@/features/calendar/form';
import { isValidTimeZone } from '@/features/calendar/zone';
import { mayBeStored } from '@/lib/http';
import type { Outcome } from '@/lib/http';
import type { PlanInfo, SharedProps } from '@/types';
import { PACKS, billingApi, isPlanInfo } from './api';
import type { Pack } from './api';
import { dollars, longDate } from './format';
import { arrived, forget, recall, remember, returnOf } from './payment';

/** How long after the first look the next ones come, while a payment is not confirmed. Then the person asks. */
const WAITS = [3000, 6000, 12000];

type Paying = 'upgrade' | 'credits' | 'portal';
type Back = { state: 'waiting'; kind: 'upgrade' | 'credits' } | { state: 'confirmed' } | { state: 'cancelled' } | null;

const PAY_BUTTON = 'h-auto! min-h-8 max-w-full whitespace-normal! py-1.5 text-center';

/** The plan as the server has it. An answer to an earlier question never replaces the answer to a later one. */
function usePlan(version: string | null, initial: unknown) {
    const [info, setInfo] = useState<PlanInfo | null>(() => (isPlanInfo(initial) ? initial : null));
    const [failure, setFailure] = useState<string | null>(null);
    const asked = useRef(0);
    const shown = useRef(0);
    const alive = useRef(true);

    useEffect(() => {
        alive.current = true;
        return () => {
            alive.current = false;
        };
    }, []);

    /** `null` when the answer is late: the pane is gone, or a later question was answered already. */
    async function ask(question: () => Promise<Outcome<PlanInfo>>): Promise<Outcome<PlanInfo> | null> {
        const ticket = ++asked.current;
        const result = await question();
        if (!alive.current || ticket < shown.current) return null;
        if (result.ok) {
            shown.current = ticket;
            setInfo(result.value);
            setFailure(null);
        } else setFailure(result.message);
        return result;
    }

    const load = () => ask(() => billingApi.load(version));

    useEffect(() => {
        void load();
    }, [version]);

    return { info, failure, load, refresh: () => ask(() => billingApi.refresh()), alive };
}

function useReturn(owner: string, url: string, info: PlanInfo | null, refresh: ReturnType<typeof usePlan>['refresh']) {
    const [returned] = useState(() => returnOf(url));
    const [intent] = useState(() => recall(owner));
    const [back, setBack] = useState<Back>(() => {
        if (returned === 'cancelled') return { state: 'cancelled' };
        if (returned !== 'done') return null;
        // Without the kept intent, a person who is on Pro has nothing to wait for that can be seen.
        if (intent === null && info?.plan === 'pro') return null;
        return { state: 'waiting', kind: intent?.kind ?? 'upgrade' };
    });
    const [checking, setChecking] = useState(false);
    const waiting = back?.state === 'waiting';

    async function check() {
        setChecking(true);
        const result = await refresh();
        setChecking(false);
        if (result?.ok && arrived(result.value, intent)) confirm();
    }

    function confirm() {
        forget();
        setBack({ state: 'confirmed' });
        // Drops the mark from the address and brings the plan everywhere else up to date.
        router.visit('/settings/plan', { replace: true, preserveState: true, preserveScroll: true });
    }

    useEffect(() => {
        if (returned !== 'cancelled') return;
        forget();
        router.replace({ url: '/settings/plan', preserveState: true, preserveScroll: true });
    }, [returned]);

    useEffect(() => {
        if (!waiting) return;
        let timer: number | undefined;
        let stopped = false;
        // One after another, so a slow answer is not overtaken by the next question.
        const look = async (attempt: number) => {
            const result = await refresh();
            if (stopped) return;
            if (result?.ok && arrived(result.value, intent)) return confirm();
            const wait = WAITS[attempt];
            if (wait !== undefined) timer = window.setTimeout(() => void look(attempt + 1), wait);
        };
        void look(0);
        return () => {
            stopped = true;
            window.clearTimeout(timer);
        };
    }, [waiting]);

    return { back, checking, check };
}

/** One way to the payment page at a time. After an answer with an address the buttons stay busy until the page is left. */
function usePay(alive: { readonly current: boolean }, onRefused: (code: string | null) => void) {
    const [paying, setPaying] = useState<Paying | null>(null);
    const [error, setError] = useState<string | null>(null);
    const held = useRef(false);
    const keys = useRef(new Map<string, string>());

    useEffect(() => {
        // Back from the payment page can bring this one back as it was left.
        const restored = (event: PageTransitionEvent) => {
            if (!event.persisted) return;
            held.current = false;
            setPaying(null);
        };
        window.addEventListener('pageshow', restored);
        return () => window.removeEventListener('pageshow', restored);
    }, []);

    async function pay(what: Paying, name: string, ask: (key: string) => Promise<Outcome<string>>, going?: () => void) {
        if (held.current) return;
        held.current = true;
        setPaying(what);
        setError(null);
        // The same key goes again until the server is known not to have kept it.
        const key = keys.current.get(name) ?? newKey();
        keys.current.set(name, key);
        const result = await ask(key);
        if (!alive.current) return;
        if (result.ok) {
            keys.current.delete(name);
            going?.();
            window.location.assign(result.value);
            return;
        }
        if (!mayBeStored(result)) keys.current.delete(name);
        held.current = false;
        setPaying(null);
        setError(result.message);
        onRefused(result.code);
    }

    return { paying, error, pay };
}

function Section({ title, children }: { title: string; children: ReactNode }) {
    return (
        <section className="flex flex-col items-start gap-2 border-b border-hairline py-5">
            <h3 className="text-body font-semibold">{title}</h3>
            {children}
        </section>
    );
}

function Usage({ info }: { info: PlanInfo }) {
    const { allowance, creditMicros, heldMicros } = info;
    const left = (allowance === null ? 0 : allowance.grantedMicros - allowance.usedMicros) + creditMicros - heldMicros;

    return (
        <Section title="AI usage this month">
            {allowance === null ? (
                <p className="text-ui">This month&rsquo;s usage starts once the payment for it has gone through.</p>
            ) : (
                <>
                    <p className="text-ui tabular-nums">
                        {dollars(allowance.usedMicros)} of {dollars(allowance.grantedMicros)} used
                    </p>
                    <div
                        aria-hidden="true"
                        className="h-1.5 w-full max-w-[420px] overflow-hidden rounded-full bg-selected"
                    >
                        <div
                            className="h-full bg-secondary"
                            style={{
                                width: `${Math.min(100, (100 * allowance.usedMicros) / Math.max(1, allowance.grantedMicros))}%`,
                            }}
                        />
                    </div>
                </>
            )}
            {heldMicros > 0 ? (
                <p className="text-ui text-secondary tabular-nums">
                    {dollars(heldMicros)} is set aside for runs that are working.
                </p>
            ) : null}
            {left <= 0 ? <p className="text-ui">AI is paused: there is no usage or credit left to use.</p> : null}
        </Section>
    );
}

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
        if (code === 'already_pro' || code === 'pro_only') void load();
    });
    const [pack, setPack] = useState<Pack>(10);
    const banner = useRef<HTMLDivElement>(null);

    useEffect(() => {
        // The button that asked is gone with the waiting.
        if (back?.state === 'confirmed' && (document.activeElement ?? document.body) === document.body) {
            banner.current?.focus();
        }
    }, [back?.state]);

    const notice = (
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
                            <Button loading={checking} onClick={() => void check()}>
                                Check again
                            </Button>
                        </>
                    ) : back.state === 'confirmed' ? (
                        <p>Payment confirmed.</p>
                    ) : (
                        <p>You left the payment page. Nothing was bought.</p>
                    )}
                </div>
            )}
        </div>
    );

    if (info === null) {
        return (
            <div>
                {notice}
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
    const paidBefore = pro || info.purchases.length > 0 || info.creditMicros > 0;
    const manage = (
        <Button
            className={PAY_BUTTON}
            loading={paying === 'portal'}
            disabled={paying !== null}
            onClick={() => void pay('portal', 'portal', () => billingApi.portal())}
        >
            Manage payment on the payment page
        </Button>
    );

    return (
        <div>
            {notice}
            {failure === null ? null : (
                <p role="alert" className="mt-3 text-ui text-danger">
                    {failure}
                </p>
            )}
            {error === null ? null : (
                <p role="alert" className="mt-3 text-ui text-danger">
                    {error}
                </p>
            )}
            <div className="mt-3 border-t border-hairline">
                <Section title={pro ? 'Pro' : 'Basic'}>
                    {pro ? (
                        <>
                            <p className="text-ui">US$30 a month before tax.</p>
                            <p className="text-ui text-secondary">
                                Calendar, unlimited tasks, AI with US$15 of usage a month, agent runs, memory, MCP,
                                Slack and Google Calendar.
                            </p>
                            {info.endsAt !== null ? (
                                <p className="text-ui">
                                    Pro ends on {longDate(info.endsAt, zone)}. Nothing you made is deleted.
                                </p>
                            ) : info.renewsAt !== null && !info.paymentFailed ? (
                                <p className="text-ui">
                                    Renews on {longDate(info.renewsAt, zone)} at US$30 before tax.
                                </p>
                            ) : null}
                            {info.paymentFailed ? (
                                <p className="text-ui text-danger">
                                    Your last payment failed. Pro stays on while the payment company tries again. The
                                    new month&rsquo;s AI usage starts once it is paid.
                                </p>
                            ) : null}
                            {manage}
                            <p className="text-small text-secondary">
                                Change your card, see invoices or cancel there. If you cancel, Pro lasts until the end
                                of the month you paid for.
                            </p>
                        </>
                    ) : (
                        <>
                            <p className="text-ui">Free. Calendar and 50 new tasks a month, without AI or MCP.</p>
                            <p className="text-ui text-secondary">
                                Pro is US$30 a month before tax: unlimited tasks, AI with US$15 of usage a month, agent
                                runs, memory, MCP, Slack and Google Calendar.
                            </p>
                            {!info.paymentsOpen ? (
                                <p className="text-ui">Payment is not open yet.</p>
                            ) : awaited === 'upgrade' ? null : (
                                <Button
                                    variant="primary"
                                    className={PAY_BUTTON}
                                    loading={paying === 'upgrade'}
                                    disabled={paying !== null}
                                    onClick={() =>
                                        void pay('upgrade', 'upgrade', billingApi.upgrade, () =>
                                            remember({ owner, kind: 'upgrade', seen: [] }),
                                        )
                                    }
                                >
                                    Upgrade on the payment page
                                </Button>
                            )}
                            {paidBefore ? manage : null}
                        </>
                    )}
                </Section>

                {pro ? <Usage info={info} /> : null}

                {pro || info.creditMicros !== 0 ? (
                    <Section title="Credits">
                        <p className="text-ui tabular-nums">
                            {info.creditMicros < 0 ? `-${dollars(-info.creditMicros)}` : dollars(info.creditMicros)}{' '}
                            left
                        </p>
                        <p className="text-ui text-secondary">
                            {pro
                                ? 'Used after the monthly usage. Credits do not expire.'
                                : 'Credits do not expire. They wait until you are on Pro again.'}
                        </p>
                        {!pro ? null : !info.paymentsOpen ? (
                            <p className="text-ui">Payment is not open yet.</p>
                        ) : awaited === 'credits' ? null : (
                            <>
                                <fieldset disabled={paying !== null}>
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
                                <Button
                                    variant="primary"
                                    className={PAY_BUTTON}
                                    loading={paying === 'credits'}
                                    disabled={paying !== null}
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
                                </Button>
                            </>
                        )}
                    </Section>
                ) : null}

                {info.purchases.length > 0 ? (
                    <Section title="Bought">
                        <ul className="flex w-full max-w-[420px] flex-col">
                            {info.purchases.map((bought) => (
                                <li key={bought.id} className="flex justify-between gap-3 py-1 text-ui tabular-nums">
                                    <span>{longDate(bought.boughtAt, zone)}</span>
                                    <span>{dollars(bought.micros)} before tax</span>
                                </li>
                            ))}
                        </ul>
                    </Section>
                ) : null}
            </div>
        </div>
    );
}
