import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { CSSProperties, KeyboardEvent, ReactNode, RefObject } from 'react';
import { Icon } from '@/components/ui/Icon';
import { cx } from '@/components/ui/cx';
import { ICON_BUTTON } from './Composer';
import { clampBox, clampDockWidth, loadPlace, morphOnto, savePlace } from './geometry';
import type { Edge, Place } from './geometry';
import { ITEM_PANEL_ATTRIBUTE } from './itemPanelAttribute';
import { isOpening } from './opening';
import { createSettle, layoutOf } from './settle';
import { phone, useWindowDrag } from './useWindowDrag';
import type { Room } from './useWindowDrag';
import './agent.css';

/** How far from the edge the button and the window stand when nothing is beside them (tokens.css). */
const AGENT_RIGHT = 24;
/** A side panel pushes the page aside only when this much of it is left. */
const PAGE_LEFT_BESIDE_DOCK = 360;

function useRoom(panel: RefObject<HTMLElement | null>): Room | null {
    const [room, setRoom] = useState<Room | null>(null);

    useLayoutEffect(() => {
        const parent = panel.current?.parentElement;
        if (!parent) return;
        const measure = () => {
            const beside = parseFloat(getComputedStyle(parent).getPropertyValue('--agent-right'));
            const itemPanelWidth = Math.max(0, (beside || AGENT_RIGHT) - AGENT_RIGHT);
            const width = parent.clientWidth - itemPanelWidth;
            const height = parent.clientHeight;
            setRoom((was) =>
                was?.width === width && was.height === height && was.itemPanelWidth === itemPanelWidth
                    ? was
                    : { width, height, itemPanelWidth },
            );
        };
        measure();
        const resized = new ResizeObserver(measure);
        resized.observe(parent);
        const flagged = new MutationObserver(measure);
        flagged.observe(document.documentElement, { attributeFilter: [ITEM_PANEL_ATTRIBUTE] });
        return () => {
            resized.disconnect();
            flagged.disconnect();
        };
    }, [panel]);

    return room;
}

function aim(panel: HTMLElement, button: HTMLElement) {
    const { sx, sy, ox, oy } = morphOnto(layoutOf(panel), layoutOf(button));
    panel.style.setProperty('--agent-sx', `${sx}`);
    panel.style.setProperty('--agent-sy', `${sy}`);
    panel.style.setProperty('--agent-ox', `${ox}px`);
    panel.style.setProperty('--agent-oy', `${oy}px`);
}

const HANDLES: Record<Edge, string> = {
    n: 'inset-x-3 top-0 h-1.5 cursor-ns-resize',
    s: 'inset-x-3 bottom-0 h-1.5 cursor-ns-resize',
    e: 'inset-y-3 right-0 w-1.5 cursor-ew-resize',
    w: 'inset-y-3 left-0 w-1.5 cursor-ew-resize',
    ne: 'top-0 right-0 size-3 cursor-nesw-resize',
    nw: 'top-0 left-0 size-3 cursor-nwse-resize',
    se: 'bottom-0 right-0 size-3 cursor-nwse-resize',
    sw: 'bottom-0 left-0 size-3 cursor-nesw-resize',
};

type Props = {
    panelRef: RefObject<HTMLElement | null>;
    buttonRef: RefObject<HTMLButtonElement | null>;
    justOpened: RefObject<boolean>;
    leaving: boolean;
    behind: RefObject<HTMLElement | null>;
    onShrink: () => void;
    onClose: () => void;
    onKeyDown: (event: KeyboardEvent) => void;
    style: CSSProperties;
    actions: ReactNode;
    children: ReactNode;
};

export function AgentWindow(props: Props) {
    const { panelRef, buttonRef, justOpened, leaving, behind, onShrink, onClose, onKeyDown, actions, children } = props;
    const [place, setPlace] = useState(loadPlace);
    const room = useRoom(panelRef);
    const measured = room !== null;
    const morphs = useRef<boolean | null>(null);
    const [settle] = useState(() => createSettle(panelRef));

    const { docked } = place;
    const box = place.box !== null && room !== null ? clampBox(place.box, room) : place.box;
    const dockWidth = room === null ? place.dockWidth : clampDockWidth(place.dockWidth, room);

    function commit(next: Place) {
        setPlace(next);
        savePlace(next);
    }

    const { handlers, resizeByKey, abandon } = useWindowDrag({
        panel: panelRef,
        room,
        place,
        box,
        dockWidth,
        settle,
        change: setPlace,
        commit,
    });

    useLayoutEffect(() => {
        if (morphs.current !== null) return;
        morphs.current = isOpening();
        justOpened.current = morphs.current;
    }, [justOpened]);

    useLayoutEffect(() => settle.land());
    useEffect(() => settle.halt, [settle]);

    useLayoutEffect(() => {
        const panel = panelRef.current;
        const button = buttonRef.current;
        if (panel === null || button === null || !measured) return;
        aim(panel, button);
        if (leaving) {
            abandon();
            settle.leave();
            panel.dataset.phase = 'away';
            return;
        }
        if (morphs.current) {
            morphs.current = false;
            panel.style.transition = 'none';
            panel.dataset.phase = 'away';
            // Reading the layout makes the closed state the one the transition starts from.
            void panel.offsetWidth;
            panel.style.transition = '';
        }
        delete panel.dataset.phase;
    }, [leaving, measured, panelRef, buttonRef, settle, abandon]);

    useEffect(() => {
        const page = behind.current;
        if (page === null || room === null || !docked || leaving || phone()) return;
        if (room.width - dockWidth < PAGE_LEFT_BESIDE_DOCK) return;
        page.style.paddingRight = `${dockWidth + room.itemPanelWidth}px`;
        return () => {
            page.style.paddingRight = '';
        };
    }, [behind, room, docked, dockWidth, leaving]);

    function toggleDock() {
        if (panelRef.current !== null) settle.springAfterLayout(settle.visible(panelRef.current));
        commit({ ...place, docked: !docked });
    }

    const keyEdge: Edge = docked ? 'w' : 'nw';
    const edges = docked ? (['w'] as const) : (Object.keys(HANDLES) as Edge[]);
    const shown = docked ? { right: 0, width: dockWidth } : box;

    return (
        <aside
            ref={panelRef}
            aria-label="Agent"
            tabIndex={-1}
            inert={leaving}
            onKeyDown={onKeyDown}
            data-docked={docked || undefined}
            data-placed={(!docked && box !== null) || undefined}
            style={
                {
                    ...props.style,
                    ...(shown === null
                        ? {}
                        : {
                              '--agent-x': `${shown.right + (room?.itemPanelWidth ?? 0)}px`,
                              '--agent-w': `${shown.width}px`,
                          }),
                    ...(box === null ? {} : { '--agent-y': `${box.bottom}px`, '--agent-h': `${box.height}px` }),
                } as CSSProperties
            }
            className={cx(
                // Beside the item panel where there is room; elsewhere over it while the person is in this one.
                'agent-window absolute z-20 md:focus-within:z-40 flex flex-col rounded-panel bg-popover text-text shadow-float outline-none',
                'max-md:inset-x-0 max-md:bottom-[var(--kb)] max-md:top-[var(--topbar-height)] max-md:rounded-none',
            )}
        >
            <div
                {...handlers('move')}
                className={cx(
                    'flex h-11 flex-none select-none items-center gap-1 pl-3.5 pr-2',
                    !docked && 'md:cursor-grab md:touch-none md:active:cursor-grabbing',
                )}
            >
                <Icon name="sparkles" size={16} className="flex-none" />
                <h2 className="flex-1 text-ui font-semibold">Agent</h2>
                {actions}
                <button
                    type="button"
                    aria-label={docked ? 'Back to floating window' : 'Open as side panel'}
                    className={cx(ICON_BUTTON, 'max-md:hidden')}
                    onClick={toggleDock}
                >
                    <Icon name={docked ? 'float' : 'dock'} size={16} />
                </button>
                <button type="button" aria-label="Shrink agent" className={ICON_BUTTON} onClick={onShrink}>
                    <Icon name="shrink" size={16} />
                </button>
                <button type="button" aria-label="Close agent" className={ICON_BUTTON} onClick={onClose}>
                    <Icon name="x" size={16} />
                </button>
            </div>
            {children}
            {edges.map((edge) => {
                const shared = {
                    ...handlers(edge),
                    className: cx('absolute z-10 touch-none max-md:hidden', HANDLES[edge]),
                };
                return edge === keyEdge ? (
                    <button
                        key={edge}
                        {...shared}
                        type="button"
                        aria-label={
                            docked ? 'Resize agent with the arrow keys' : 'Resize agent window with the arrow keys'
                        }
                        onKeyDown={resizeByKey(edge)}
                        className={cx(
                            shared.className,
                            'rounded-tag focus-visible:outline-2 focus-visible:outline-accent-text',
                        )}
                    />
                ) : (
                    <div key={edge} {...shared} aria-hidden />
                );
            })}
        </aside>
    );
}
