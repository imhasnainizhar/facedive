import { useSyncExternalStore } from 'react';
import { Button, Icon } from '@/components/ui';
import { agentOf } from '@/features/agent/store';

export function PlanWeekButton({ owner, onPlan }: { owner: string; onPlan: () => void }) {
    const store = agentOf(owner);
    const sending = useSyncExternalStore(
        store.subscribe,
        () => store.read().sending,
        () => false,
    );

    return (
        <Button loading={sending} onClick={onPlan} className="ml-1.5">
            {sending ? null : <Icon name="sparkles" size={14} />}
            Plan my week
        </Button>
    );
}
