Rev: 6 | Updated: 2026-12-28

# Design system

Facedive takes Cal.com's dark look as its reference (U-54, U-55): near-black neutral surfaces, soft raised cards, a near-white main button, tight headings. Its approach, not its logo, font, artwork or wording. Dark only (BH-APP-05).

The tokens live in `resources/css/tokens.css` as CSS variables, wired into Tailwind there. Change a value there and nowhere else.

## Tokens
- Font: Inter, bundled from npm, never from a font service. Tabular figures for times and money.
- Surfaces, all neutral: page `#0F0F0F`, sidebar `#141414`, card `#171717`, popover, dialog and panel `#1C1C1C`, hover `rgba(255,255,255,.05)`, selected `rgba(255,255,255,.08)`, hairline `rgba(255,255,255,.09)`; edge of an input at least 3:1 on every surface it sits on (WCAG 1.4.11).
- Text: `#F2F2F2`; secondary `#A3A3A3`; faint `#8A8A8A` for icons, placeholders and large text only. Small text at least 4.5:1.
- Radius: 8 rows, inputs, events; 10 buttons; 12 popovers; 16 cards, dialogs, panels; 6 tags; 4 checkboxes.
- Elevation: a raised thing has a hairline ring, a 1px light line inside its top edge (`inset 0 1px 0 rgba(255,255,255,.06)`) and a soft dark shadow.
- Type: landing display `clamp(2.75rem, 7vw, 6rem)` semibold, tracking -0.04em, line 1.0; page title 32/40 semibold, tracking -0.02em; section heading 20/26 semibold; body 16/24; interface 14/20; small 12/16.
- Spacing: 4px base. Hit area at least 44 on phones.
- Tag and event tints stay as they were; text on them at least 4.5:1.

## Accent
Seven, White by default (BR-APP-01). The root carries `data-accent="white|blue|red|orange|green|purple|pink"`, set by the server; signed-out pages get white. Each sets three variables, and components use only these:

| Accent | `--accent-fill` | `--accent-on` (text on the fill) | `--accent-text` |
|---|---|---|---|
| White | `#E8E8E8` | `#0F0F0F` | `#F2F2F2` |
| Blue | `#2076CB` | `#FFFFFF` | `#398FE5` |
| Red | `#D04246` | `#FFFFFF` | `#E85E62` |
| Orange | `#B25E0B` | `#FFFFFF` | `#D9730D` |
| Green | `#2B835C` | `#FFFFFF` | `#4D9F7B` |
| Purple | `#8D63AC` | `#FFFFFF` | `#A27EBD` |
| Pink | `#BD4A87` | `#FFFFFF` | `#CC6C9F` |

Text on a fill is always `text-accent-on`, never a fixed white or black. Used for: the one main button per view, today's date mark, the current-time line, ticked checkboxes, the focus ring, links (underlined). The second button is `rgba(255,255,255,.05)` with a hairline. The picker is seven small round labelled buttons in Settings > Appearance.

## Motion
Durations 120 (press), 240 (menus), 450 (panels), 600 to 1000 only on the landing page. Curves: enter `cubic-bezier(.16,1,.3,1)`, exit `cubic-bezier(.7,0,.84,0)`, move `cubic-bezier(.65,0,.35,1)`. Exits are a quarter faster. Anything a hand drives follows it directly and settles with a spring. Only transform and opacity move. App screens are quiet; the landing page is cinematic. Every effect has a still version for `prefers-reduced-motion` (BH-APP-09).

## Shell (every signed-in screen, U-54, U-61)
Sidebar `#141414`: account row (round letter tile, the person's name alone, small chevron); then one list without a heading: Calendar, Tasks, Memory, Agent; Settings at the foot. It, and Settings in the account menu, open the settings dialog over the current page, and closing the dialog asks the page for its props again. `/settings/{section}` stays for direct links. On phones the sidebar becomes a menu button.

Page: one compact header row, no breadcrumb above it and no large page icon. Left: the page name at 20px semibold with one short secondary line under it (Calendar: the week's dates). Right: the view switch (Calendar, List) as a small segmented control, Today with the arrows, the quiet action and the one main button. A hairline below, then the content, with the full height left to it. On phones the header is at most two rows: menu button, name and the main button; then dates on one line, arrows and the view switch. Quiet actions go into a "..." menu there.

An empty panel (the agent without a model) shows a small icon, one line and one button, centred.

## Settings (U-68)
A large dialog over the page (about 960 by 680, full screen on phones), opened and closed with the panel motion. Left: a search field, then short grouped lists with icons: You (Account, Appearance), Agent (AI models, Memory, Runs), Connections, Plan. Only sections that exist in the current mode. Right: a sticky title with one line under it, then raised cards. Each card is one subject: rows with label and short help on the left and the control on the right, divided by hairlines. State is a small status chip (Connected, Paused, Needs you), never a paragraph. Connections are tiles with an icon, name, chip and one action, details opening inside. Appearance shows a small live preview of the calendar in the chosen accent. Saves happen in place with a quiet Saved mark; a form with several fields gets a save bar only when something changed. Dangerous things sit last in their own card.

## Copy
Plain words, sentence case, no slogans. No invented numbers about the product, no testimonials, no other company's logo.

## Never
Copied Cal.com or Adaline artwork, fonts or wording; colour-filled navigation; more than one main button per view; explanatory paragraphs where a label does the job; text under 12px. Gradients and glow only in the landing page's 3D scenes.
