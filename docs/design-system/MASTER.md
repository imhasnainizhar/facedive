Rev: 2 | Updated: 2026-12-26

# Design system

Facedive looks like Notion's dark mode: calm, flat, quiet. Same layout, proportions, density and behaviour; not its logo, emoji set, artwork or wording; and none of these: databases, nested page trees, slash menu, templates, teamspaces (U-01, U-20, U-22). Dark only; a light theme is deferred (BH-APP-05).

The tokens live in `resources/css/tokens.css` as CSS variables, wired into Tailwind there. Change a value there and nowhere else.

## Tokens
- Font: Inter, bundled from npm (`@fontsource-variable/inter`), never loaded from a font service. Fallback `ui-sans-serif, -apple-system, "Segoe UI", sans-serif`. Tabular figures (`tabular-nums`) for times and money.
- Surfaces: page `#191919`, sidebar `#202020`, popover, dialog and side panel `#252525`, hover `rgba(255,255,255,.055)`, selected `rgba(255,255,255,.08)`, hairline `rgba(255,255,255,.094)`; the edge of an input or select `rgba(255,255,255,.38)` (`--field-line`, `border-field`; 3.5:1 on page, sidebar and popover, WCAG 1.4.11), `.55` on hover. Hairlines elsewhere stay `.094`.
- Text: `#E3E2E0`; secondary `#9B9A97`; faint `#8D8C89` for icons, placeholders and large text only (5.2:1 on page, 4.6:1 on popover), never other small text. Small text is secondary or brighter.
- Radius: 6 for rows, buttons, inputs and events; 10 for popovers, dialogs and panels; 4 for tags; 3 for checkboxes. Square corners only on the landing feature grid (BR-APP-06).
- Shadow only on floating things: `0 8px 24px rgba(0,0,0,.4)` plus a hairline ring.
- Type: page title 40/48 bold; section heading 20/26 semibold; body 16/24; interface 14/20 (medium for navigation and buttons); small 12/16. Panel title 32/40 bold (`text-panel-title`; `text-heading` on phones); wordmark 22/28 bold, tracking -0.03em (`text-wordmark`). Tailwind: `text-title`, `text-heading`, `text-body`, `text-ui`, `text-small`, `text-panel-title`, `text-wordmark`.
- Spacing: 4px base. Sidebar 240 wide; sidebar rows 30 high, 8 padding, 8 gap to an 18px stroke icon, 2 between rows. Buttons 32 high, 14px medium. Top bar 44 high. Text pages: column max 720 to 900, side padding 96 on desktop, 16 to 24 on phones. Hit area at least 44 on phones.
- Tags and event tints (text on them is `#E3E2E0`): grey `#373737`, brown `#603B2C`, orange `#854C1D`, yellow `#765724` (5.1:1 under `#E3E2E0`), green `#2B593F`, blue `#28456C`, purple `#492F64`, pink `#69314C`, red `#6E3630`.

## Accent
Six accents: Blue, Red, Orange, Green, Purple, Pink. Blue until a person picks another (BR-APP-01). The root element carries `data-accent="blue|red|orange|green|purple|pink"`; the server sets it from the signed-in person's choice and signed-out pages always get blue (BH-APP-04). Each accent is a pair of variables:

| Accent | `--accent-fill` (white text on it) | `--accent-text` (text on `#191919`) |
|---|---|---|
| Blue | `#2076CB` | `#398FE5` |
| Red | `#D04246` | `#E85E62` |
| Orange | `#B25E0B` | `#D9730D` |
| Green | `#2B835C` | `#4D9F7B` |
| Purple | `#8D63AC` | `#A27EBD` |
| Pink | `#BD4A87` | `#CC6C9F` |

White on every fill is at least 4.62:1 and every text shade on `#191919` at least 5.16:1 (WCAG contrast ratio, computed from these values); on the popover `#252525` the lowest is Green, 4.79:1. The Inertia progress bar uses `--accent-text`.

Use the accent ONLY for: the primary button, today's date mark, the current-time line, ticked checkboxes, the focus ring, links, and the outline of an AI suggestion. Selected navigation is grey, never accent. Buttons other than the one primary are plain text or hairline.

The only place a person chooses an accent is Settings > Appearance, signed in (BR-APP-02): six 14px round dots (filled with `--accent-text`, a `#191919` check on the selected one; 3.5:1 or more on the selected row), each a real labelled button. Never a full-width strip of labelled boxes.

## Shell (every signed-in screen)
Sidebar `#202020`: workspace row (letter tile, the person's name with "Facedive", small chevron, compose icon at the right); then Search, Home, Agent; a small secondary heading "Private" with Calendar, Tasks, Memory; Settings at the bottom; it, and Settings in the account menu, open the settings dialog over the current page without leaving it, and closing the dialog asks the page for its props again. `/settings/{section}` stays for direct links. No hairline box around anything. Page: 44px top bar with breadcrumb (icon and page name) at the left, quiet "Edited 2h ago"-type text and a "..." button at the right. Then the page. On phones the sidebar becomes a menu button and the content is one column.

## Copy
Plain words, sentence case, no slogans. No invented numbers about the product, no testimonials, no other company's logo.

## Never
Hard black boxes, outlined button grids, monospaced figures, colour-filled navigation, coloured left bars on events, gradients, glow, tracked capitals, explanatory paragraphs where a label does the job, text under 12px, more than one filled button per view.
