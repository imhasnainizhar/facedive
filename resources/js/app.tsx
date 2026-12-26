import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';
import { accentOfProps, applyAccent } from '@/features/settings/accent';

void createInertiaApp({
    serverHead: true,
    progress: {
        color: '#398FE5',
    },
});

// The server sets data-accent on the first load; this keeps it right as people navigate and change it.
router.on('navigate', (event) => {
    applyAccent(accentOfProps(event.detail.page.props));
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
