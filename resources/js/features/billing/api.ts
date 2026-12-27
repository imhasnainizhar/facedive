// The requests of docs/architecture/billing.md and the checks on what comes back.

import { GENERIC, UNREADABLE, isRecord, isString, send } from '@/lib/http';
import type { Outcome } from '@/lib/http';
import type { PlanInfo } from '@/types';

export const PACKS = [10, 20, 50] as const;
export type Pack = (typeof PACKS)[number];

const isDateOrNull = (value: unknown): boolean =>
    value === null || (isString(value) && !Number.isNaN(Date.parse(value)));

export function isPlanInfo(value: unknown): value is PlanInfo {
    if (!isRecord(value)) return false;
    const { plan, paymentsOpen, renewsAt, endsAt, paymentFailed, hasCustomer, allowance, purchases } = value;
    return (
        (plan === 'basic' || plan === 'pro') &&
        typeof paymentsOpen === 'boolean' &&
        typeof paymentFailed === 'boolean' &&
        typeof hasCustomer === 'boolean' &&
        isDateOrNull(renewsAt) &&
        isDateOrNull(endsAt) &&
        (allowance === null ||
            (isRecord(allowance) &&
                typeof allowance.usedMicros === 'number' &&
                typeof allowance.grantedMicros === 'number')) &&
        [value.creditMicros, value.heldMicros, value.leftMicros].every((micros) => typeof micros === 'number') &&
        Array.isArray(purchases) &&
        purchases.every(
            (bought) =>
                isRecord(bought) &&
                isString(bought.id) &&
                typeof bought.micros === 'number' &&
                typeof bought.refundedMicros === 'number' &&
                isString(bought.boughtAt) &&
                isDateOrNull(bought.boughtAt),
        )
    );
}

const unreadable = { ok: false, message: GENERIC, code: UNREADABLE } as const;

/** The address of the payment page. Anything but a web address is refused: the browser is sent there. */
async function paymentPage(path: string, body?: unknown): Promise<Outcome<string>> {
    const result = await send('POST', path, body);
    if (!result.ok) return result;
    const url = isRecord(result.value) ? result.value.url : null;
    return isString(url) && /^https?:\/\//.test(url) ? { ok: true, value: url } : unreadable;
}

export const billingApi = {
    upgrade: (key: string) => paymentPage('/billing/upgrade', { key }),
    credits: (key: string, dollars: Pack) => paymentPage('/billing/credits', { key, dollars }),
    portal: () => paymentPage('/billing/portal'),
    async refresh(): Promise<Outcome<PlanInfo>> {
        const result = await send('POST', '/billing/refresh');
        if (!result.ok) return result;
        const plan = isRecord(result.value) ? result.value.plan : null;
        return isPlanInfo(plan) ? { ok: true, value: plan } : unreadable;
    },
    /** The settings page as data, for the dialog that sits over another page. */
    async load(version: string | null): Promise<Outcome<PlanInfo>> {
        const headers: Record<string, string> = { 'X-Inertia': 'true' };
        if (version !== null) headers['X-Inertia-Version'] = version;
        const result = await send('GET', '/settings/plan', undefined, { headers });
        if (!result.ok) return result;
        const props = isRecord(result.value) && isRecord(result.value.props) ? result.value.props : null;
        const plan = props?.planSettings;
        return isPlanInfo(plan) ? { ok: true, value: plan } : unreadable;
    },
};
