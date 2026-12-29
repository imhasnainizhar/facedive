import { TODAY_INDEX } from '../sample';
import type { SampleItem } from '../sample';
import type { WeekItem } from './Week';

export const keyed = (items: readonly SampleItem[]): readonly WeekItem[] =>
    items.map((item, index) => ({ ...item, key: `s${index}` }));

export const ALL_DAYS: readonly number[] = [0, 1, 2, 3, 4, 5, 6];

export const daysShown = (narrow: boolean, day: number = TODAY_INDEX): readonly number[] => (narrow ? [day] : ALL_DAYS);
