import { item } from './sample';

export const REQUEST = 'Plan my week around the dentist on Tuesday.';

/** A close crop of the week: the days the agent writes into, so that what flies is the subject. */
export const PLAN_DAYS: readonly number[] = [1, 3, 4];

export const CHANGES = [
    { day: 'Tue', item: item(1, 'Focus: Q1 plan', '10:00', '12:00', 'event', 'work') },
    { day: 'Thu', item: item(3, 'Book the venue', '15:00', '16:00', 'task', 'admin') },
    { day: 'Fri', item: item(4, 'Review the week', '15:00', '16:00', 'task', 'personal') },
];
