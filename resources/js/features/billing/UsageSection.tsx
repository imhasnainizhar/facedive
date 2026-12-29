import { Card, Chip } from '@/features/settings/kit';
import type { PlanInfo } from '@/types';
import { Row } from './Row';
import { dollars } from './format';

export function UsageSection({ info }: { info: PlanInfo }) {
    const { allowance, heldMicros, leftMicros } = info;

    const paused = leftMicros <= 0;

    return (
        <Card title="AI usage this month">
            <Row control={paused ? <Chip tone="paused">Paused</Chip> : null}>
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
            </Row>
            {heldMicros > 0 ? (
                <Row>
                    <p className="text-ui text-secondary tabular-nums">
                        {dollars(heldMicros)} is set aside for runs that are working.
                    </p>
                </Row>
            ) : null}
            {paused ? (
                <Row>
                    <p className="text-ui">AI is paused: there is no usage or credit left to use.</p>
                </Row>
            ) : null}
        </Card>
    );
}
