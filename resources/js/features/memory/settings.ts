// What Settings > Memory shows, read as data so that the dialog can sit over any page (docs/architecture/memory.md).

import { saved } from '../settings/api';
import type { Saved } from '../settings/api';
import { isHabit, isMemory } from './api';
import { isRecord, send } from '@/lib/http';
import type { MemorySettingsProps } from '@/types';

export function parseMemorySettings(body: unknown): MemorySettingsProps | null {
    if (!isRecord(body) || !isRecord(body.props) || !isRecord(body.props.memorySettings)) return null;
    const { memories, habits, learns, uses, online } = body.props.memorySettings;
    if (!Array.isArray(memories) || !memories.every(isMemory)) return null;
    if (!Array.isArray(habits) || !habits.every(isHabit)) return null;
    if (typeof learns !== 'boolean' || typeof uses !== 'boolean' || typeof online !== 'boolean') return null;
    return { memories, habits, learns, uses, online };
}

export async function loadMemorySettings(assetVersion: string | null): Promise<Saved<MemorySettingsProps>> {
    const headers: Record<string, string> = { 'X-Inertia': 'true' };
    if (assetVersion !== null) headers['X-Inertia-Version'] = assetVersion;
    return saved(await send('GET', '/settings/memory', undefined, { headers }), parseMemorySettings, 'memory');
}
