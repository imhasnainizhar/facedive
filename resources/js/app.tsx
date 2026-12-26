import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';
import { ToastProvider } from '@/components/ui/Toast';
import { accentOfProps, applyAccent } from '@/features/settings/accent';

void createInertiaApp({
    serverHead: true,
    progress: {
        color: '#398FE5',
    },
    withApp: (app) => <ToastProvider>{app}</ToastProvider>,
});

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
