import type { ReactNode } from 'react';
import { Button } from '@/components/ui/Button';
import type { Paying } from './usePay';

export type PayState = { paying: Paying | null; blocked: boolean };

export function PayButton(props: {
    what: Paying;
    state: PayState;
    variant?: 'primary';
    onClick: () => void;
    children: ReactNode;
}) {
    const { what, state, variant, onClick, children } = props;
    return (
        <Button
            {...(variant === undefined ? {} : { variant })}
            className="h-auto! min-h-8 max-w-full whitespace-normal! py-1.5 text-center"
            loading={state.paying === what}
            disabled={state.blocked}
            onClick={onClick}
        >
            {children}
        </Button>
    );
}

export function PaymentClosed() {
    return <p className="text-ui">Payment is not open yet.</p>;
}
