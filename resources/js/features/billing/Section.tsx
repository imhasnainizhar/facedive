import type { ReactNode } from 'react';

export function Section({ title, children }: { title: string; children: ReactNode }) {
    return (
        <section className="flex flex-col items-start gap-2 border-b border-hairline py-5">
            <h3 className="text-body font-semibold">{title}</h3>
            {children}
        </section>
    );
}
