// The way to the payment page and back. The success address is /settings/plan?payment=done, the cancel address
// /settings/plan?payment=cancelled. What was asked for is kept in this tab, to tell when it has arrived.

import { isRecord, isString } from '@/lib/http';
import type { PlanInfo } from '@/types';

/** What the address says about how the person came back. */
export type ReturnMark = 'done' | 'cancelled' | null;

export type Intent = { owner: string; kind: 'upgrade' | 'credits'; seen: string[] };

const STORED = 'facedive.paying';

export function returnOf(url: string): ReturnMark {
    const value = new URLSearchParams(url.split('?')[1] ?? '').get('payment');
    return value === 'done' || value === 'cancelled' ? value : null;
}

/** Whether what was paid for is there. Credits are there once a purchase that was not there before is listed. */
export function arrived(info: PlanInfo, intent: Intent | null): boolean {
    if (intent?.kind === 'credits') return info.purchases.some(({ id }) => !intent.seen.includes(id));
    return info.plan === 'pro';
}

/** What to say to a person who left the payment page. The cancel address does not tell: another tab may have paid. */
export function afterCancel(info: PlanInfo, intent: Intent | null): 'confirmed' | 'nothing' | 'unknown' {
    if (intent === null) return 'unknown';
    return arrived(info, intent) ? 'confirmed' : 'nothing';
}

// A browser that refuses storage still pays; it only cannot tell which payment it came back from.
export function remember(intent: Intent): void {
    try {
        sessionStorage.setItem(STORED, JSON.stringify(intent));
    } catch {
        return;
    }
}

export function recall(owner: string): Intent | null {
    try {
        const kept: unknown = JSON.parse(sessionStorage.getItem(STORED) ?? 'null');
        if (!isRecord(kept) || kept.owner !== owner || !Array.isArray(kept.seen) || !kept.seen.every(isString)) {
            return null;
        }
        return kept.kind === 'upgrade' || kept.kind === 'credits' ? { owner, kind: kept.kind, seen: kept.seen } : null;
    } catch {
        return null;
    }
}

export function forget(): void {
    try {
        sessionStorage.removeItem(STORED);
    } catch {
        return;
    }
}
