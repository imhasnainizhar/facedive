Rev: 2 | Updated: 2026-12-28

# Landing page in 3D

Serves BR-APP-06, BH-APP-07 to BH-APP-10. Plain `three`, no React renderer or scroll library: two scenes don't earn them. Real DOM carries all text and product UI (CSS 3D), WebGL carries only light and depth, so the page reads without it.

`resources/js/features/landing/scene/` exports, from `index.ts`:

- `useScrollProgress(ref, onProgress: (p: number) => void)`: 0 when the element's top reaches the viewport's bottom, 1 when its bottom reaches the viewport's top; passive scroll, one shared rAF, eased; no React state per frame. Under reduced motion calls once with 0.5 and never again.
- `useReducedMotion(): boolean`, `useCanRender3d(): boolean` (WebGL, 768px or wider, not reduced motion).
- `<HeroScene className progress={ref} />` and `<EndingSky className progress={ref} />`, where `progress` is `RefObject<number>`; absolutely positioned, `aria-hidden`, no pointer events. Each has a CSS-only still version, draws only while on screen and the tab is visible, caps pixel ratio at 1.5, and frees the GPU on unmount.
- `<Cursor />`: mouse only (BH-APP-08); grows over `a`, `button` and `[data-cursor]`, showing the attribute's text as a label.

`three` is loaded with a dynamic `import()` inside the scenes, so it is its own chunk.

## Scroll feel (BH-APP-19)

Two parts, both in `scene/`:
- `useScrollProgress` follows the real position through a damped follower with a top speed, so a jump in position never becomes a jump in the picture. It always arrives, and snaps when the element is off screen.
- `useBalancedScroll()`, called once by the landing page: smooths a mouse wheel or trackpad and compresses large deltas (small ones pass 1:1, bigger ones grow ever more slowly, with a top speed in viewport heights per second). It moves the real scroll position, so sticky, anchors, find in page and the scrollbar keep working. It steps aside for keyboard, scrollbar, anchor links, touch, zoom (ctrl+wheel), nested scrollers and reduced motion, and is removed when the page is left.

Rejected: a scroll library (one wheel handler does not earn it) and moving the page with a transform (breaks sticky and find in page).
