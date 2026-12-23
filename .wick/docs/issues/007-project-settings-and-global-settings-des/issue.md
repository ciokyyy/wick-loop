---
title: Project settings And Global settings design disparity.
status: done
resolution: fixed
---

## Problem

![captur--de-ecran-2026-12-18-200355](attachments/captur--de-ecran-2026-12-18-200355.png)

![captur--de-ecran-2026-12-18-200409](attachments/captur--de-ecran-2026-12-18-200409.png)


Currently as you can see, these two are completly different, in design/feel/animation/font size/ centration, make them look the same and feel the same, adapt the tabs layout from project settings to global settings

## Report (waiting for approval)

### Root cause
- Both scopes share `SettingsShell.svelte`, but only project settings mount through `ProjectPage.svelte`, which owns the remount key, `viewSwap` scroll wrapper, centered `max-w-[920px]` column and `rise{amount:5,delay:20}` motion. Panel padding sits inside that column, so project cards are 872px wide.
- Global pages (`Settings`, `Providers`, `Usage`, `Status`, `Plugins`, `Prompts`) are bare siblings in `web/src/routes/+layout.svelte:1227-1263`. Each owns its scroll container, padding, width (Status uses 1040px), `in:rise|global` motion and a compact `rounded-xl` card recipe. Cards are 920px wide.
- `Settings.svelte:190-195` adds a second full-width "jump to section" bar under the tabs, which project settings lack.
- Typography differs: project `rounded-2xl p-4 sm:p-6`, 14px h2, 13px fields; global `rounded-xl px-3.5 py-2`, 12px fields.

### Proposed change
1. Extract the `ProjectPage.svelte:39-43` wrapper into a shared settings content shell; use it for every global tab branch in `+layout.svelte` and drop the per-page scroll/padding/`in:rise|global` wrappers (`Settings`, `Providers`, `Usage`, `Status`, `Plugins`). Status moves to the 920px column.
2. Remove the Preferences jump row (or move it inside the 920px column without the full-width border).
3. Restyle `Settings.svelte` cards and type to the project recipe.
4. Update `Settings.test.ts`, `SettingsShell.test.ts`, `ProjectPage.test.ts`; run `bun run check`, `bun run test`, `bun run build`, `scripts/check`.

### Questions
```openui
root = Grill("Issue 007 decisions", [{question: "What to do with the Preferences jump row?", options: [{label: "Remove it", detail: "Matches project settings; drops a tested feature", recommended: true}, {label: "Keep it inside the 920px column", detail: "No full-width border"}]}, {question: "How deep should the unification go?", options: [{label: "Wrapper, motion, jump row and Preferences card/type", detail: "Keep the floating Save dock", recommended: true}, {label: "Wrapper and motion only", detail: "Smallest change"}, {label: "Everything incl. all global pages and inline Save", detail: "Largest change"}]}, {question: "Add a back chevron to the global shell?", options: [{label: "No, keep project-only", detail: "Global is the host root", recommended: true}, {label: "Yes", detail: "Back to the active project sessions"}]}])
```

## Answers

Grill: Issue 007 decisions
1. What to do with the Preferences jump row?:
  A · Remove it — Matches project settings; drops a tested feature
2. How deep should the unification go?:
  C · Everything incl. all global pages and inline Save — Largest change
3. Add a back chevron to the global shell?:
  custom answer — no back chevron on either of them

## Fix notes

- Added `SettingsContent.svelte` as the shared 920px scrolling/transition column extracted from `ProjectPage.svelte`; `ProjectPage` and every global settings branch in `+layout.svelte` (Settings, Providers, Usage, Status, Plugins, Prompts) now use it. Removed per-page scroll/padding/max-width and `in:rise|global` wrappers, so Status uses the 920px column instead of 1040px.
- Removed the Preferences jump row, its scroll code/imports, and the floating dirty save dock. `Settings.svelte` now uses the project card/spacing/typography recipe (`rounded-2xl` cards, 14px headings, 13px labels/hints) with an inline Revert / Save changes row disabled while clean.
- Removed the project back chevron from `SettingsShell.svelte` and `ProjectPage.svelte`; the global shell has no back chevron either.
- Restyled Providers, Usage/UsageWindow, Status/StatusSystem/StatusTokens, Plugins and Prompts to the same card/type/spacing recipe, and updated `web/AGENTS.md`.
- Updated `Settings.test.ts`, `ProjectPage.test.ts` and `SettingsShell.test.ts` for no jump row, inline Save and no back chevron.

Verification:
- Focused Vitest on 12 affected suites: 88 passed.
- `cd web && bun run test`: 92 files, 766 tests passed.
- `cd web && bun run check` (svelte-check): 0 errors, 0 warnings.
- `cd web && bun run build`: exited 0.
- `scripts/check`: fmt, deny, machete, clippy, openapi, generated, icons and wire-diff passed; web was unchanged and skipped; the script failed on unrelated Rust changes exceeding the comment budget (`crates/api/src/plugins.rs`, `crates/daemon/src/ext_plugins.rs`, `crates/daemon/src/launch.rs`, `crates/daemon/src/runner.rs`, `crates/daemon/tests/plugins.rs`, `crates/tools/src/jail.rs`, `crates/tools/src/lib.rs`, `crates/tools/src/mcpclient.rs`, `crates/tools/src/skillpath.rs`, `crates/tools/src/skills.rs`) and one nextest timeout in `tools::find` (`a_slow_cold_connect_falls_back_then_warms_without_poisoning_the_cooldown`; 1435 passed, 1 timed out, 8 skipped), which also exceeded the nextest budget.
