// The agent's answer as React elements: paragraphs, line breaks, bold, lists and inline code. Nothing is ever put into
// the page as HTML, links go only to http(s) addresses, and an image is never loaded: its address could carry what the
// agent read to whoever runs that server.

import type { ReactNode } from 'react';

// A label and an address are bounded: an unclosed `[` would otherwise be scanned to the end of the line from every
// bracket, and a result may be 200,000 characters of them.
const INLINE =
    /!\[([^\]]{0,200})\]\(([^)\s]{0,1000})\)|\[([^\]]{1,200})\]\(([^)\s]{1,1000})\)|\*\*([^*]+)\*\*|`([^`]+)`|(https?:\/\/[^\s<>()[\]]+)/g;
const BULLET = /^\s*[-*]\s+(.*)$/;
const NUMBERED = /^\s*(\d+)[.)]\s+(.*)$/;

/** The address when it is a web address, else null. */
function webAddress(target: string): string | null {
    try {
        const url = new URL(target);
        return url.protocol === 'http:' || url.protocol === 'https:' ? url.href : null;
    } catch {
        return null;
    }
}

function Link({ href, children }: { href: string; children: ReactNode }) {
    return (
        <a
            href={href}
            target="_blank"
            rel="noopener noreferrer"
            className="text-accent-text underline underline-offset-2 hover:brightness-125 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text"
        >
            {children}
        </a>
    );
}

function inline(text: string): ReactNode[] {
    const nodes: ReactNode[] = [];
    let from = 0;
    for (const match of text.matchAll(INLINE)) {
        if (match.index > from) nodes.push(text.slice(from, match.index));
        from = match.index + match[0].length;
        const key = match.index;
        const [, imageAlt, imageTarget, label, target, bold, code, bare] = match;
        if (imageTarget !== undefined) {
            nodes.push(<span key={key}>{imageAlt === '' ? 'Image' : imageAlt}</span>);
        } else if (label !== undefined && target !== undefined) {
            const href = webAddress(target);
            nodes.push(
                href === null ? (
                    <span key={key}>{label}</span>
                ) : (
                    <span key={key}>
                        <Link href={href}>{label}</Link> <span className="text-secondary">({href})</span>
                    </span>
                ),
            );
        } else if (bold !== undefined) {
            nodes.push(<strong key={key}>{inline(bold)}</strong>);
        } else if (code !== undefined) {
            nodes.push(
                <code key={key} className="rounded-tag bg-selected px-1 py-px font-mono text-[0.92em]">
                    {code}
                </code>,
            );
        } else if (bare !== undefined) {
            // A full stop or comma that ends the sentence is not part of the address.
            const address = bare.replace(/[.,;:!?]+$/, '');
            const href = webAddress(address);
            nodes.push(
                href === null ? (
                    bare
                ) : (
                    <Link key={key} href={href}>
                        {address}
                    </Link>
                ),
            );
            if (address !== bare) nodes.push(bare.slice(address.length));
        }
    }
    if (from < text.length) nodes.push(text.slice(from));
    return nodes;
}

type Block =
    | { kind: 'p'; lines: string[] }
    | { kind: 'ul'; items: string[] }
    | { kind: 'ol'; items: string[]; start: number };

function blocksOf(text: string): Block[] {
    const blocks: Block[] = [];
    for (const line of text.replace(/\r\n?/g, '\n').split('\n')) {
        const last = blocks.at(-1);
        if (line.trim() === '') {
            blocks.push({ kind: 'p', lines: [] });
            continue;
        }
        const bullet = BULLET.exec(line);
        const numbered = NUMBERED.exec(line);
        if (bullet === null && numbered === null) {
            if (last?.kind === 'p') last.lines.push(line);
            else blocks.push({ kind: 'p', lines: [line] });
        } else if (bullet !== null) {
            if (last?.kind === 'ul') last.items.push(bullet[1] ?? '');
            else blocks.push({ kind: 'ul', items: [bullet[1] ?? ''] });
        } else if (numbered !== null) {
            // A blank line ends the list, so the next one starts at the number the text gives it.
            if (last?.kind === 'ol') last.items.push(numbered[2] ?? '');
            else blocks.push({ kind: 'ol', items: [numbered[2] ?? ''], start: Number(numbered[1]) });
        }
    }
    return blocks.filter((block) => (block.kind === 'p' ? block.lines.length > 0 : true));
}

export function AnswerText({ text }: { text: string }) {
    return (
        <div className="flex flex-col gap-2 break-words text-ui">
            {blocksOf(text).map((block, at) => {
                if (block.kind === 'p') {
                    return (
                        <p key={at}>
                            {block.lines.flatMap((line, row) =>
                                row === 0 ? inline(line) : [<br key={`br${row}`} />, ...inline(line)],
                            )}
                        </p>
                    );
                }
                const items = block.items.map((item, row) => <li key={row}>{inline(item)}</li>);
                return block.kind === 'ul' ? (
                    <ul key={at} className="list-disc pl-5">
                        {items}
                    </ul>
                ) : (
                    <ol key={at} start={block.start} className="list-decimal pl-5">
                        {items}
                    </ol>
                );
            })}
        </div>
    );
}
