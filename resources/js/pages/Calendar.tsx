import { usePage } from '@inertiajs/react';
import { AppShell } from '@/components/shell/AppShell';
import { CalendarView } from '@/features/calendar/CalendarView';
import type { CalendarMode } from '@/features/calendar/CalendarView';
import { isValidTimeZone } from '@/features/calendar/zone';
import type { CalendarProps, SharedProps } from '@/types';

function viewOf(url: string): CalendarMode {
    return new URLSearchParams(url.split('?')[1] ?? '').get('view') === 'list' ? 'list' : 'calendar';
}

export default function Calendar(props: CalendarProps) {
    const page = usePage<SharedProps>();
    const view = viewOf(page.url);
    const { user } = page.props;
    const zone = user?.timezone ?? 'UTC';
    const timeZone = isValidTimeZone(zone) ? zone : 'UTC';

    return (
        <AppShell
            current={view === 'list' ? 'tasks' : 'calendar'}
            title={view === 'list' ? 'Tasks' : 'Calendar'}
            icon={view === 'list' ? 'check-square' : 'calendar'}
        >
            <CalendarView {...props} view={view} timeZone={timeZone} owner={user?.id ?? ''} />
        </AppShell>
    );
}
