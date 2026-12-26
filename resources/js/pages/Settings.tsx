import { router, usePage } from '@inertiajs/react';
import { AppShell } from '@/components/shell/AppShell';
import { SettingsDialog, sectionOf } from '@/features/settings/SettingsDialog';

/** A direct link to one settings section; opened from inside the app, the dialog sits over the current page instead. */
export default function Settings() {
    const { url } = usePage();

    return (
        <>
            <AppShell current="settings" title="Settings" icon="settings">
                <div />
            </AppShell>
            <SettingsDialog
                section={sectionOf(url)}
                onSection={(section) => router.visit(`/settings/${section}`, { preserveState: true })}
                onClose={() => router.visit('/calendar')}
            />
        </>
    );
}
