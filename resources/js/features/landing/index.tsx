import { usePage } from '@inertiajs/react';
import type { SharedProps } from '@/types';
import { AgentScene } from './AgentScene';
import { Ending } from './Ending';
import { Features } from './Features';
import { Hero } from './Hero';
import { PeopleAtWork } from './people';
import { Cursor, useBalancedScroll } from './scene';
import { SiteNav } from './SiteNav';
import { Story } from './story/Story';
import { TryWeek } from './TryWeek';
import './landing.css';

export function LandingPage() {
    const { mode } = usePage<SharedProps>().props;
    useBalancedScroll();

    return (
        <div className="min-h-screen overflow-x-clip bg-page text-text">
            <Cursor />
            <SiteNav mode={mode} />
            <main>
                <Hero mode={mode} />
                <Story />
                <TryWeek />
                <PeopleAtWork />
                <AgentScene platform={mode === 'platform'} />
                <Features mode={mode} />
            </main>
            <Ending mode={mode} />
        </div>
    );
}
