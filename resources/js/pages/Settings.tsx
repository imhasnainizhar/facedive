import { AppShell } from '@/components/shell/AppShell';
import { SettingsDialog } from '@/features/settings/SettingsDialog';

export default function Settings() {
    return (
        <>
            <AppShell current="settings" title="Settings" icon="settings">
                <div />
            </AppShell>
            <SettingsDialog />
        </>
    );
}
