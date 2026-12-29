import type { Layer } from '../sample';

/** Steps 1 to 3 each bring one plane forward; the last lays them all flat. */
export const STEPS: readonly { layer: Layer | 'grid' | 'all'; title: string; line: string }[] = [
    { layer: 'grid', title: 'The grid', line: 'Your week, hour by hour.' },
    { layer: 'tasks', title: 'Your tasks', line: 'At the time you gave them.' },
    { layer: 'events', title: 'Your events', line: 'Beside your tasks, on the same days.' },
    { layer: 'runs', title: 'Agent runs', line: 'Each shows whether it is planned or done.' },
    { layer: 'all', title: 'All together', line: 'One finished week.' },
];
