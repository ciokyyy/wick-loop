---
title: UI motion
description: "How Wick animates layout, panels, overlays, routes and Session lists with transform and opacity, plus reduced-motion behaviour."
sidebar:
  order: 9
---

# UI motion

Wick moves between screens with transforms and opacity only. No transition animates width, height or another layout dimension, so Feed and Composer keep their frame budget. Motion comes from CSS tokens, Svelte transitions and the Web Animations API in `web/src/lib/motion.ts`; no animation library is installed. Every enter has a matching exit, and reduced motion makes every change land instantly.

## Duration and easing tokens

Durations live in `web/src/app.css` and are read by `motion.ts`:

| Token | Value | Used for |
| --- | --- | --- |
| `--dur-micro` | 120 ms | rail fades, tooltip and small popover responses |
| `--dur-fast` | 180 ms | compact tabs, panels and small surfaces |
| `--dur-base` | 240 ms | shell push, drawer and route changes |
| `--dur-exit` | 170 ms | exits and dismissing overlays |
| `--dur-standard` | `var(--dur-base)` (240 ms) | standard transitions including Session list reorder |
| `--dur-enter` | 280 ms | arrival transforms |
| `--dur-emphasis` | 340 ms | emphasis transitions |
| `--dur-instant` | `var(--dur-micro)` (120 ms) | instant step alias |

Easing tokens are `--ease-spring-tactile`, `--ease-fluid`, `--ease-out-expo` and `--ease-smooth` (which aliases `--ease-out-expo`).

`motion.ts` exposes matching steps (`instant`, `fast`, `exit`, `standard`, `emphasis`, `enter`) through `motionParams(step)`. The `standard` step reads `--dur-base` and falls back to `--dur-standard`; `instant` reads `--dur-micro` and falls back to `--dur-instant`; `exit` reads `--dur-exit` and falls back to `--dur-fast`. Prefer those helpers so timing stays consistent.

## Desktop shell push

For desktop shell push layouts, verify at 1280x800. `animateDrawerPush(targets, opts)` takes `{ el, fromX, toX }` targets and `{ durationMs, easing, onSettle }`. Each target animates a single `transform: translateX(...)` with transient `will-change: transform`, removes `will-change` when the animation finishes or is cancelled, and calls `onSettle` once when the animation finishes. The returned cancel aborts the pending finish and clears `will-change` without calling `onSettle`. Under reduced motion or when `durationMs <= 0`, it resets inline transform and calls `onSettle` synchronously.

## Compact sheet and mobile tab stage

`SessionSplitPane` switches to compact mode at 900 px and below and enables `mobileTabMode` when compact with mobile panels (`mobile: 'tab'`). At 640 px and below the right-hand sheet spans full width. `@ui-sdk/svelte/drawer` surfaces use `[data-starting-style]` and `[data-ending-style]`; `.ui-drawer-right` enters with a transform transition over `--dur-emphasis` and `--ease-out-expo`, exits over `--dur-exit` with `--ease-exit`, and the backdrop fades. `.ui-mobile-stage` is a single-cell grid (`grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(0, 1fr)`) for overlapping an outgoing and incoming view without reflow.

## Directional view and tab motion

`viewSwap` accepts `axis: 'x' | 'y'` (default vertical), `direction: 1 | -1` and `step`. With `axis: 'x'`, the incoming view translates from `direction * 14` px to zero while fading in; `direction: 1` is forward (enters from the right) and `-1` is back (enters from the left). Use horizontal `viewSwap` for route, Project, Settings and right-panel tab changes so navigation direction matches motion. When swapping views, keep both mounted for the transition in a grid-overlap container with paired `in:viewSwap|global` and `out:fadeAt|global={{ step: 'exit' }}`; keep vertical `viewSwap` for stacks where a horizontal slide would imply the wrong hierarchy.

## Overlays and `|global` transitions

Positioned overlays from `@ui-sdk/svelte` (`Dialog`, `AlertDialog`, `Popover`, `Menu`, `Select`, `Drawer`, `Tooltip`) mark their first frame with `data-starting-style` and closing frames with `data-ending-style`. In `app.css`, `.ui-popup`, `.ui-backdrop`, `.ui-drawer-right` and `.ui-drawer-bottom` animate opacity and transform over the duration tokens; exits use `--dur-exit` and `--ease-exit`.

Svelte transitions on elements inside conditional or portal containers need the `|global` modifier. Without it, a parent-driven unmount skips the exit transition. Pair enters and exits (`in:rise|global` with `out:fadeAt|global`, `in:sheetSlide|global` with `out:sheetSlide|global`) for menus, dialogs and drawers.

## Virtualized Session list reorder

`SessionList` renders rows with `@tanstack/svelte-virtual`. Each row has an outer slot positioned by `transform: translateY(item.start)` and a single inner wrapper for its content. The inner wrapper performs FLIP reordering with the Web Animations API against `--dur-standard`: before the list updates, row rectangles are captured; after the update, rows that moved animate from their previous offset to zero. Outer slot positions stay untouched, so virtualization and scrolling do not fight the animation.

Svelte only allows `animate:flip` on the direct child of a keyed `{#each}` block, and `SessionList`'s outer row slot is already that direct child. The inner wrapper therefore drives FLIP directly with `element.animate`. Reordering covers all four virtual row kinds: band, project, session and loader.

New rows enter with `in:arrive|global`. Enter animations are skipped during the initial mount and while a scroll is active, so scrolling the virtual list never produces a wave of arrivals. Existing rows reorder with FLIP and newly inserted non-scroll rows arrive once.

## Reduced motion

`prefers-reduced-motion: reduce` is governed by ADR-0067. Under reduced motion every Svelte transition completes instantly (`duration: 0`), `animateDrawerPush` synchronously applies final inline styles and calls `onSettle`, and CSS `[data-starting-style]` / `[data-ending-style]` transitions collapse to `0.01ms` with transform travel removed. No travel remains, and layout commits in the same frame.

## Verify a motion change

1. Run `cd web && bun run test -- src/lib/motion.test.ts src/lib/components/SessionList.test.ts`.
2. Run `cd web && bun run check` and `cd web && bun run build`.
3. Check the browser at 1280x800 and 390x844: reorder, expand and scroll the Session list; confirm no vertical jump or flicker and `document.documentElement.scrollWidth === document.documentElement.clientWidth`.
4. Repeat with the browser emulating `prefers-reduced-motion: reduce` and confirm changes land immediately.