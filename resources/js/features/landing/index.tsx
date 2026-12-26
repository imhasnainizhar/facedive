import { usePage } from '@inertiajs/react';
import type { SharedProps } from '@/types';
import { AddTaskDemo } from './AddTaskDemo';
import { FeatureGrid } from './FeatureGrid';
import { Hero } from './Hero';
import { SiteFooter } from './SiteFooter';
import { SiteNav } from './SiteNav';

export function LandingPage() {
    const { mode } = usePage<SharedProps>().props;

    return (
        <div className="flex min-h-screen flex-col bg-page text-text">
            <SiteNav mode={mode} />
            <main>
                <Hero mode={mode} />
                <section
                    id="demo"
                    aria-labelledby="demo-title"
                    className="mx-auto w-full max-w-[1440px] px-11 pt-40 max-[999px]:px-4 max-[900px]:pt-28"
                >
                    <h2
                        id="demo-title"
                        className="mx-auto max-w-[900px] text-balance text-center text-[clamp(32px,5vw,56px)] font-semibold leading-[1.07] -tracking-[0.03em]"
                    >
                        Add a task and watch it land on your week.
                    </h2>
                    <AddTaskDemo />
                </section>
                <FeatureGrid />
            </main>
            <SiteFooter mode={mode} />
        </div>
    );
}
