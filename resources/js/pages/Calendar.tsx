import { usePage } from '@inertiajs/react';
import { CalendarView } from '@/features/calendar/CalendarView';
import type { CalendarMode } from '@/features/calendar/CalendarHeader';
import { isValidTimeZone } from '@/features/calendar/zone';
import type { CalendarProps, SharedProps } from '@/types';

function viewOf(url: string): CalendarMode {
    return new URLSearchParams(url.split('?')[1] ?? '').get('view') === 'list' ? 'list' : 'calendar';
}

export default function Calendar(props: CalendarProps) {
    const page = usePage<SharedProps>();
    const { user } = page.props;
    const zone = user?.timezone ?? 'UTC';
    const timeZone = isValidTimeZone(zone) ? zone : 'UTC';

    return <CalendarView {...props} view={viewOf(page.url)} timeZone={timeZone} owner={user?.id ?? ''} />;
}
