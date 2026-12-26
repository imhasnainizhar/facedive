// The contract's types (docs/architecture/interface-contract.md), word for word. Mirrored by src/http/payloads.rs.
export type Tag = 'work' | 'personal' | 'admin' | 'health';
export type Task = {
    id: string;
    title: string;
    status: 'todo' | 'done';
    dueOn: string | null;
    startMinute: number | null;
    durationMinutes: number | null;
    tag: Tag | null;
    doneAt: string | null;
};
export type Event = { id: string; title: string; startsAt: string; endsAt: string; source: 'own' | 'google' };
export type Limit = { used: number; max: number };
export type Accent = 'blue' | 'red' | 'orange' | 'green' | 'purple' | 'pink';

// Shared props on every page: `mode`, `user` and `flash`.
export type Mode = 'platform' | 'self-host';
export type Plan = 'basic' | 'pro';
export type User = {
    id: string;
    name: string;
    email: string;
    timezone: string;
    accent: Accent;
    plan: Plan | null; // null in self-host
};
export type Flash = { status: string | null };
export type SharedProps = { mode: Mode; user: User | null; flash: Flash };

// Props of the pages that take some beside the shared ones.
export type RegisterProps = { signupOpen: boolean };
export type CalendarProps = {
    /** Differs on every full load, and is absent from a visit that asks for `weekStart` alone. */
    loadedAt: string;
    weekStart: string;
    today: string;
    tasks: Task[];
    events: Event[];
    listTasks: Task[];
    moreDone: string | null;
    limit: Limit | null;
};
