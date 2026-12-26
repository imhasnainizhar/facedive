import type { Tag } from '@/types';

/** The tint of a tag chip and of a task block (tokens in resources/css/tokens.css). Colour is never the only sign. */
export const TAG_TINT: Record<Tag, string> = {
    work: 'bg-tint-blue',
    personal: 'bg-tint-green',
    admin: 'bg-tint-orange',
    health: 'bg-tint-pink',
};

export const TAG_LABEL: Record<Tag, string> = {
    work: 'Work',
    personal: 'Personal',
    admin: 'Admin',
    health: 'Health',
};

export const TAGS: readonly Tag[] = ['work', 'personal', 'admin', 'health'];

export function TagChip({ tag }: { tag: Tag }) {
    return (
        <span className={`inline-flex h-[22px] items-center rounded-tag px-2 text-ui text-text ${TAG_TINT[tag]}`}>
            {TAG_LABEL[tag]}
        </span>
    );
}
