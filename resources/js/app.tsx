import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';
import { useEffect } from 'react';
import { ToastProvider, useToast } from '@/components/ui/Toast';
import { resetModels } from '@/features/agent/models';
import { closeAgent } from '@/features/agent/store';
import { closeStore } from '@/features/calendar/store';
import { closeDrafts } from '@/features/memory/drafts';
import { closeRuns } from '@/features/runs/store';
import { closeSuggestions } from '@/features/suggestions/store';
import { accentOfProps, applyAccent } from '@/features/settings/accent';
import { endAccentPickers } from '@/features/settings/appearance';

function ownerOf(props: Record<string, unknown>): string | null {
    const user = props.user;
    return typeof user === 'object' && user !== null && 'id' in user && typeof user.id === 'string' ? user.id : null;
}

/** When the signed-in person changes or signs out, what the last one left running must not reach the next. */
function EndOfSession({ first }: { first: string | null }) {
    const { clear } = useToast();

    useEffect(() => {
        let owner = first;
        const seen = ({ detail }: { detail: { page: { props: Record<string, unknown> } } }) => {
            const now = ownerOf(detail.page.props);
            if (now === owner) return;
            owner = now;
            clear();
            closeStore();
            closeRuns();
            closeAgent();
            closeSuggestions();
            closeDrafts();
            resetModels();
            endAccentPickers();
        };
        const offNavigate = router.on('navigate', seen);
        const offSuccess = router.on('success', seen);
        return () => {
            offNavigate();
            offSuccess();
        };
    }, [first, clear]);

    return null;
}

void createInertiaApp({
    serverHead: true,
    progress: {
        color: 'var(--accent-text)',
    },
    withApp: (app, { page }) => (
        <ToastProvider>
            <EndOfSession first={ownerOf(page.props)} />
            {app}
        </ToastProvider>
    ),
});

// Inertia has read the first page by now. Left in the document it would keep the first person's name, email and tasks
// for whoever uses this tab next, however the session ended (BR-ACC-08).
document.querySelector('script[data-page]')?.remove();

// The server sets data-accent on the first load; this keeps it right as people navigate and change it. A page from
// the browser's history is as old as its last visit, accent included, so it is asked for again.
router.on('navigate', ({ detail }) => {
    if (detail.type === 'history') router.reload();
    else applyAccent(accentOfProps(detail.page.props));
});
router.on('success', ({ detail }) => applyAccent(accentOfProps(detail.page.props)));

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
