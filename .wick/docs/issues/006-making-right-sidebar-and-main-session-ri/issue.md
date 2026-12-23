---
title: Making right sidebar and main session right sidebar look similar
status: done
resolution: fixed
---

## Problem

![133832](attachments/133832.png)

![133831](attachments/133831.png)

Right now these two look different whereas maybe because it's the same project it should look the same just not session specific yk?

## Fix report (pending acceptance)

### Current state
- The session right sidebar (`web/src/lib/components/SessionHub.svelte`) sits below the shared app header inside the compact right-panel layer. It has a project workspace card, the `Jump to a page or setting…` row, uppercase sections with counts, and compact `min-h-11` rows with 28px icon tiles, orange active border/tint and chevrons. It includes `Session`/`Context`/`Files`/`Spec`/`Cache` alongside project items (`Editor`, `Issues`, `Prompts`, `Skills`, `Plugins`) and ends with the orange `New session` button.
- The global settings menu (`web/src/lib/components/SettingsMenu.svelte`) is currently a full-screen `fixed inset-0` sheet teleported to `body`. It covers the shared app header with its own `← Menu` header and renders large `min-h-12 rounded-2xl bg-[#121520]` cards under `Project · <name>`, `Global` and `Commands`.
- Both menus belong to the same Project, so only session-specific destinations should differ. Project-scoped destinations such as Editor and Issues can stay, but the overall shell, header, icons and sizes must match the session sidebar.

### Proposed change
1. Keep the shared app header and place the settings menu in the same right-panel layer below it instead of covering the viewport. Remove the menu's separate `← Menu` header (and its oversized header button). Inside the app header preserve the same height/safe inset, back arrow, two-line title/subtitle block and right panel toggle sizing as the session header. The header back action should close the settings menu first before normal navigation; gear toggle and Escape close remain.
2. Restyle the settings menu body with `SessionHub`'s exact shell classes:
   - Top project workspace card (`W` badge, project name, `Project workspace`, chevron) calling the existing project callback.
   - Same `Jump to a page or setting…` search row with `⌘K` calling `onpalette`.
   - Same uppercase section labels with counts and same rows (`min-h-11 rounded-xl`, `size-7` icon tile, 12px medium title, 16px icon, chevron, orange active border/tint, green Status dot).
   - Proposed sections: `Project` (Project settings, Editor, Issues), `Pages` (Prompts, Skills, Plugins), `Settings & options` (Settings, Providers, and Usage/Status only when their plugins are enabled), and `Commands` (Commands). Omit only session-specific rows (`Session`, `Context`, `Files`, `Spec`, `Cache`) and the `New session` footer.
   - Keep existing labels/callbacks (`onproject`, `onsettings`, `onproviders`, `onusage`, `onstatus`, `onpalette`) and plugin gating. Add callbacks for Editor, Issues, Prompts, Skills and Plugins; Editor/Issues open the current or latest project session with that right-panel tab active, or remain disabled with a short reason when the project has no session.
3. Lift/bind the settings menu open state through `ProjectBar.svelte` / `+layout.svelte` so the shared header's back button can close it, matching the way the session right panel registers its back handler.

### Files and checks
- `web/src/lib/components/SettingsMenu.svelte`: shared headerless sheet below the app header, `SessionHub` workspace/search/section/row layout, project rows kept and session rows omitted.
- `web/src/lib/components/SettingsMenu.test.ts`: cover workspace card/project callback, palette row, section labels, project destination callbacks, gated Usage/Status, absence of session rows and absence of the old `Menu` header.
- `web/src/lib/components/ProjectBar.svelte` and `web/src/routes/+layout.svelte`: pass new callbacks, expose settings open state and route mobile header back to close the sheet first. Update `web/src/routes/layout.test.ts` for the back behavior.
- `web/src/lib/components/SessionHub.svelte` / `SessionHub.test.ts`: unchanged.
- Wickslate design board: `.wick/editor/pages/issue-006-sidebar/page.json` and `boards/01-unified-sidebar-v2.html` (revised mockup beside the session reference, with identical header dimensions and project rows included).

### Notes
- Recommended default: the settings sheet keeps the shared app header content for the current view (title/subtitle varies by page, controls and sizing do not) and starts below it; it does not render its own `Menu` bar.
- The menu remains project/global only: session-specific rows and `New session` are intentionally absent.

```openui
root = Board("issue-006-sidebar", "01-unified-sidebar", "Proposed settings sidebar vs session sidebar", 800)
```

## Fix notes

### Changed files
- `web/src/lib/components/SettingsMenu.svelte`: restyled as a headerless right-side sheet below the shared app header using `SessionHub` geometry/icons/sections, bindable `open` state, gear toggle and Escape close, gated Usage/Status, project rows without session rows or New session footer, and disabled reasons for Editor/Issues.
- `web/src/lib/components/SettingsMenu.test.ts`: updated and expanded coverage for shared shell, workspace/palette callbacks, sections, active orange styling, gated rows, disabled reasons, and gear/Escape behavior.
- `web/src/lib/components/ProjectBar.svelte`: added bindable `settingsOpen` and forwarded the new Editor/Issues/Prompts/Skills/Plugins callbacks and disabled reasons.
- `web/src/lib/components/ProjectBar.test.ts`: updated row/callback expectations and added disabled-reason and active-styling coverage.
- `web/src/routes/+layout.svelte`: wired settings callbacks, derived current/latest project session and Editor/Issues panel availability, opens the matching right-panel tab, sets `--app-header-height` from the measured shared header, and makes the header back button and `beforeNavigate` close the settings sheet first.
- `web/src/routes/layout.test.ts`: added tests for header back and browser back closing settings before the right panel, latest-session Editor navigation, Issues right-panel opening, and no-session disabled reasons.
- `SessionHub.svelte`, `SessionSplitPane.svelte`, wickslate plugin and unrelated WIP files were not changed.

### Checks
- `cd web && bun run test -- src/lib/components/SettingsMenu.test.ts src/lib/components/ProjectBar.test.ts src/routes/layout.test.ts --reporter=dot`: passed (3 files, 40 tests).
- `cd web && bunx svelte-check --tsconfig ./tsconfig.json`: passed (0 errors, 0 warnings).
- `scripts/check-comments`: passed.
- `git diff --check -- <6 changed files>`: passed.
- `scripts/check`: exited 1. Rust stages, web build, svelte-check and fallow health (88 >= 87.9) passed, but full web vitest failed on two untouched tests: `web/src/lib/figcraft-web.test.ts` (`TypeError: Cannot redefine property: revokeObjectURL` at line 21, pre-existing interference from `Status.test.ts` defining a non-configurable URL property) and `web/src/lib/model-picker.test.ts` (5s timeout under 5 workers). Both passed standalone (10/10); a full web rerun had only the figcraft failure (758/759). Budgets also exceeded: fmt 7768ms > 5000ms and total 241823ms > 240000ms.
