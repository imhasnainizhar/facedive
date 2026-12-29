import { ITEM_PANEL_FLAG } from '../calendar/ItemPanel';

/** On the root element while the item panel is open. */
export const ITEM_PANEL_ATTRIBUTE = `data-${ITEM_PANEL_FLAG.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}`;
