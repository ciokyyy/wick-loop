# Design

The shared grammar for the app's surfaces. Code owns the values; this file owns
the contract, so a new rail or sheet copies the tokens instead of inventing a
duration.

## Sidebar

Wide screens (Tailwind `lg`, 1024 px and up) show one left rail, `Sidebar.svelte`:
276 px expanded, auto-collapsing to the 62 px icon rail on Global settings routes and
non-Sessions Project tabs, on `--sidebar` (`#0B0D14`) with a right border. It holds
the Project switcher, `+ New session`, the Session list (`SessionList` in its `compact`
form, the open Session marked) and a one-row 44 px footer dock (Usage, Providers,
Status, Project settings and Settings) whose current route carries `aria-current="page"`.
The active rail icon and indicator are Global blue (`--accent-global #60A5FA`) on
Global host pages (`settings`, `providers`, `usage`, `status`, `plugins`, `prompts`)
and Local ember (`--brand #EB5324`) on Project / Session routes. The sidebar is not
shown on the design canvas.

Phones have no rail: the Sessions tab of the Project screen (`ProjectBar` over
`ProjectPage`) is the way in, and the Session header's back link returns to it.
The right inspector opens as a sheet below `lg`, carrying the four core tabs
`Context | Files | Spec | Cache` plus external plugin slots. On desktop it slides in from
the right at `--dur-standard`; below `lg` it appears instantly with no slide. A frameless
plugin keeps no host header, so the desktop host draws a `× Close` pill in the panel's
top-right corner while the phone keeps the session header's Back control.

Rules:

- Nothing hard-codes a duration or easing at the call site; read the tokens
  below through `motion.ts` (`motionParams`, `popPanel`, `viewSwap`, `rise`,
  `sheetSlide`, `createSpring`) instead of bespoke timing.
- Never write `0.5s`, `300ms` or a bezier literal in a component. If a surface
  needs a new step, add a `--dur-*` token and read it.
- Ugoku-style exponential-out (`--ease-out-expo`, `cubic-bezier(0.16, 1, 0.3, 1)`)
  drives entrances, sheets and spring-like HUD motion; ordinary colour and
  background transitions use `--ease-smooth`. `createSpring` presets
  (`snappy`/`gentle`/`tactile`) are the only springs.
- Reduced motion wins: `@media (prefers-reduced-motion: reduce)` in `app.css`
  zeroes transitions and CSS animations, `motionParams()` returns zero duration,
  `createSpring()` sets instantly and `staggerDelay()` returns 0.
- Components use unstyled `@ui-sdk/svelte` parts; never overwrite `data-slot`.
  `bits-ui` is not a dependency.

## Sheets

The phone form of the agent pill (`FigcraftAgentHud.svelte`) is a frosted glass
floating HUD (`bg-surface-1/85 backdrop-blur-xl shadow-popover`, `in:popPanel`);
below 640 px the opened pill becomes a full-width bottom sheet (`sheet` +
`sheet-up` keyframes scoped to `max-width: 639px`, `--dur-standard`/`--ease-smooth`).
Anything that anchors to an edge uses these tokens too.

## Motion scale

| Token | Value | Use |
| --- | --- | --- |
| `--dur-micro` / `--dur-instant` | `90ms` | hover/tint/press feedback |
| `--dur-fast` | `140ms` | quick state changes |
| `--dur-exit` | `140ms` | exits and dismissals |
| `--dur-base` / `--dur-standard` | `200ms` | drawers, sheets, popovers and view swaps |
| `--dur-enter` | `220ms` | entrances |
| `--dur-emphasis` | `260ms` | one-off emphasis (meters, larger moves) |
| `--dur-focal` | `320ms` | focal reveals and telemetry entrances |
| `--ease-out-expo` / `--ease-smooth` | `cubic-bezier(0.16, 1, 0.3, 1)` | entrances, sheets and default transitions |
| `--ease-out-quint` | `cubic-bezier(0.22, 1, 0.36, 1)` | fast decelerating moves |
| `--ease-in-out-quint` | `cubic-bezier(0.83, 0, 0.17, 1)` | reversible content moves |
| `--ease-exit` | `cubic-bezier(0.4, 0, 1, 1)` | exits |

## Colour floors

`--fg-4` (`#8D94AD`) is the lightest muted text and holds at least 5.64:1 AA on every page surface, because it carries real content: timestamps, counts, captions. Disabled controls use their own `--fg-disabled` (`#6D748D`) so "unavailable" still reads as unavailable. Any interactive chip, switch, reorder arrow, icon button, inline link or `<summary>` is at least 24x24 on desktop; below `sm` (639.98px), `.btn`, `.icon-btn`, `.field`, `.seg` and primary phone controls reach at least 44x44 (`min-height: 2.75rem`, `min-width: 2.75rem` for icons).

## Surfaces, UI kit and plugins

Surfaces use the Ember Instrument scale: `--surface-0` (`#090A0F`) page, `--sidebar`
(`#0B0D14`), `--surface-1` (`#0F121B`) cards, `--surface-2` (`#161A27`) controls and
`--surface-3` (`#1E2334`) active/hover; text runs `--fg-1 #F3F4F8`, `--fg-2 #C6CCE0`,
`--fg-3 #A4ACC6`, `--fg-4 #8D94AD` and `--fg-disabled #6D748D`. Local ember is
`--brand`/`--accent-local #EB5324`; Global host blue is `--accent-global #60A5FA`.
Three self-hosted fonts via `@font-face`: `IBM Plex Sans` (`--font-sans`), `Space Grotesk` (`--font-display`) and `IBM Plex Mono` (`--font-mono`). Cards pair
`--border`/`--border-strong` hairlines with `--shadow-card`, `--shadow-popover` and
`--shadow-dock` plus a 1 px inset top highlight. Code and log wells use `--code-bg`
(`#0B0D14`) and `--code-border` in the mono face; state colours come only from
`--status-working`, `--status-needs`, `--status-done`, `--status-failed` and
`--failed-fg`.

Interactive primitives come from unstyled `@ui-sdk/svelte` parts through the local
wrappers in `web/src/lib/components/ui/` and direct exports (Field/FieldLabel/
FieldDescription, Input, PasswordInput, Switch, Slider, Select, Button, Dialog,
AlertDialog, Popover, Collapsible, Tabs, SegmentedControl, Meter, Progress). They
consume the `--ui-*` bridge tokens in `web/src/app.css` (`--ui-background`,
`--ui-foreground`, `--ui-muted`, `--ui-border`, `--ui-ring`, `--ui-overlay`,
`--ui-destructive`, `--ui-shadow`, `--ui-radius`, `--ui-font-*`) and never overwrite
a component's `data-slot`; reset trigger chrome with utilities. `bits-ui` is gone.

Plugins stay inside the same visual system: `PluginGate.svelte` and `PluginMount.svelte`
render the Ember Instrument shimmer skeleton, calm disabled empty state and error recovery
card; plugin-slotted project/settings tabs inherit `SettingsShell`; plugin
preferences and prompts use the same Field/Input/Textarea/Button/Collapsible kit and
`motion.ts` tokens, so plugin UI carries no separate palette or motion scale.

## Ember Instrument (Phase 3)

- **Motion system:** `web/src/lib/motion.ts` is the Svelte-first layer (`motionParams`, `slide`, `rise`, `slideUp`, `slideDown`, `fadeAt`, `collapse`, `intentSwap`, `arrive`, `launch`, `popPanel`, `viewSwap`, `sheetSlide`, `springConfig`/`createSpring`, `staggerDelay`, `MOTION_CLASS`), reading the duration and easing tokens above and returning zero/instant values under reduced motion. Popup and drawer states also use the CSS classes from `@ui-sdk/svelte` (`ui-popup`, `ui-backdrop`, `ui-drawer-bottom`, `ui-drawer-right`) and `ui-press`.
- **Navigation:** `Sidebar.svelte` auto-collapses to the 62 px rail on Global settings routes (`settings`, `providers`, `usage`, `status`, `plugins`, `prompts`) and non-Sessions project tabs; its Show sidebar button expands the rail for the current route without changing the saved preference, and active tone is Global blue there and Local ember on Project / Session routes. `ProjectSwitcher.svelte` is the searchable Project picker (name over root, live counts, Add project folder) with a `⌘P` keycap. The right inspector (`SessionSplitPane.svelte`) holds the four core tabs `Context | Files | Spec | Cache` plus external `session.rightPanel` plugin slots.
- **Plugin hydration:** `+layout.svelte` keeps `pluginsReady` false until `refreshPlugins()` settles, then exposes plugin-owned navigation, header actions, composer actions, right panels and commands, so the SPA hydrates without empty-slot flashes.
- **Phone shell:** root layout is `h-[100dvh] min-h-[100dvh]`; Tailwind `@utility safe-pt`, `safe-pb`, `safe-pl` and `safe-pr` apply `env(safe-area-inset-*)` (`safe-pb` keeps a 0.75rem floor) to top headers, the composer footer, bottom sheets (`SessionDialog`, `AddMcpServer`) and the mobile right-inspector sheet. The installed app is edge-to-edge (`viewport-fit=cover`, `apple-mobile-web-app-status-bar-style=black-translucent`), and `theme-color` plus the manifest `theme_color`/`background_color` stay on `--surface-0` (`#090A0F`) so the frosted header paints the status bar and home indicator with no colour seam. At `max-width: 639.98px`, primary controls and all `.btn`, `.icon-btn`, `.field` and `.seg` targets are at least 44px.
- **OpenUI:** assistant Markdown fenced ` ```openui ` blocks are parsed by `web/src/lib/openui/parser.ts`, registered in `library.ts` (`MetricGrid`, `DataTable`, `Callout`, `BarChart`, `ActionBar`, `Grill`) and rendered directly by `OpenUIBlock.svelte` through `@openuidev/svelte-lang` without a generic OPENUI header or Rendered/Raw controls; unclosed streaming blocks show a skeleton and invalid closed blocks fall back to raw source.

## Built surfaces beyond the mocks

The 2026-12-14 sweep added behaviour the mock pages do not draw yet:

- **Session find:** `⌘F` (or the header's search button) opens a bar under the quota
  line. An empty query lists the delivered user and steer turns as `Prompt N`; a
  query lists prompts, messages, tool rows and notices. `Enter` jumps to the row and
  flashes it, `Shift+Enter` walks back. Matches are not highlighted in the list
  because the snippet is a window of the text, not the text itself.
- **Sidebar:** `⌘B` collapses the rail and `wick.sidebar` remembers it.
- **Settings:** a chip strip above the cards jumps to a section, three sliders carry
  numeric presets, and a floating frosted dirty dock (`in:popPanel`/`out:popPanel`)
  appears only while dirty or saving, with the unsaved count, Discard and Save.
- **Status:** SDK Tabs glide between System and Tokens; the first sample draws an
  elevated skeleton in the page's own layout, the storage panel reads `Measuring…`
  until the cached walk returns, and a failed read offers `Retry`, which is the only
  path that forces a refresh. Gauges animate smoothly, horizontal bars use SDK
  Meter, and the token filters collapse behind `Filters (n)` on phones.
- **Search and filters:** the Available providers list always shows its search field;
  Skills adds a search field plus a `SegmentedControl` of origin pills and pins a
  frosted detail header with Collapsible history; Craft apps and MCP servers each add
  a search field and an `Enabled only` pill; Plugins adds search, kind/status filters
  and a Collapsible log viewer.
- **Feed:** a sub-second run reads `<1s`, a diff never gets sequential line numbers,
  and a background notice renders as a feed block with its log path under the title. Tool rows are flush
  full-width with a status dot and neutral tool icon, no verb pills or left rails; a
stream error and its retry cycle share one in-place recovery card. Answer Markdown lists keep white markers with roomier spacing and 1.62 line height; file links become inline icon chips instead of an end-of-message shelf. Each turn ends with an `Updated files` card built from the execute children’s actual file stats (the right inspector still lists every file in the Session). Grill rounds render as an interactive OpenUI `Grill` card: one question at a time with lettered options, the recommended pick marked, a custom answer field, per-question Skip, a final broader clarification, and one submitted reply with every answer. The same direct feed rendering applies to every OpenUI block, with no generic OPENUI header or Rendered/Raw controls.

## Mocks

`design.figcraft` (repo root) holds the 1:1 FigCraft mocks: the chat composer,
`Project tools` (280 px, `#171717`, now the Craft apps list on the MCP tools tab) and `Agent · phone drawer`.
The `Sidebar nav & Project page · proposals` page holds the Project page at
`/p/<id>/project/<tab>` with underline tabs (Sessions, General, Rules, MCP tools,
Env, Skills), plus the folder picker, delete Project, add-project and add-MCP-server
dialogs. The ticket plan is `.scratch/sidebar-project-page/`.
`Project screen · Sessions (no sidebar)` replaces the sidebar: a 56 px header
(Project switcher, mono root path, `+ New session`, `Settings ⌄` menu with Usage,
Providers, Status and Settings), a tab row and a 720 px column. Session rows are
52 px (3 px harness bar, title 14, `ago · model` 12 `--fg-4`, right: Working,
Failed or Goldfish). Motion: tab body `rise` at `--dur-standard`, one underline
that glides between tabs, rows enter staggered, hover at `--dur-instant`.
General holds a `Project` card (`#262626`, radius 12, padding 24) and a `Danger
zone` card with a `#5A2A2A` border and a red-outline `Delete project…` button.
The Skills screens (`Skills · desktop`, `Skill · desktop`) use the same 720 px
body — the list groups skills by scope, a row opens the detail.
The `Usage, Providers & Settings · Astryx dark` page reworks the three views the
footer's Settings popover opens on that same shell: `Usage · desktop`,
`Providers · desktop` and `Settings · desktop`, each with a 720 px body.
`Usage · desktop` leads with a toolbar (refresh caption plus a secondary Refresh
button), then one card per surface: a subscription card with a head row per
provider and a meter (label, 6 px track, reset caption) per window, and a balance
card for API-key providers. `Providers · desktop` is a list, not a grid: connected
rows carry the provider mark, its kind and `Manage` with a chevron, and available
rows carry a Connect button. `Settings · desktop` is one column of cards — a 14
SemiBold section title, then 56 px rows split by a hairline, with a value pill,
segmented control or toggle on the right — under a 52 px sticky save bar
(`All changes saved`, Discard, Save) that overlaps the clipped bottom as a scroll
cue. Two usage-only alternatives sit beside it on the same page, exploring
per-family limits instead of a top-down list: `Usage · rings · desktop` puts one
card per provider in a single row, left to right — a rounded chip with the
provider mark and its name, then 32 px percentage rings
(green under 70%, amber above, red from 90%) each labelled with its window
underneath: Claude (5h, Week, a Fable family probe), Antigravity (5h, Week,
Gemini, Argon) and ChatGPT (5h, Week). The card-per-provider shape is what lets
the row reflow on narrower screens; rings and labels shrink before the card
would wrap. `Usage · windows · desktop`
lays three provider columns side by side (Claude, ChatGPT, Antigravity, the last
four meters tall) with 4 px tracks, so the 5-hour, weekly and quota windows read
left to right rather than stacked.
The design editor (`Editor · desktop`, `Editor · phone`) puts the agent in a docked
340 px rail (`#171717`) instead of a corner pill: header, feed with the last turns,
and a composer card with a context chip. `Rail · collapsed` is the 48 px slim state;
on a phone the same rail is a bottom sheet over the canvas.
`Skill · editor` is the editing state of the skill detail: same shell and header, a
toolbar with the file name, a dirty dot and Discard/Save, then the code card
(`#171717`, mono 12, gutter, active-line `#262626`) and a line-count status row.
The `Status · Astryx dark` page (`824633720833`) holds the locked baseline pair
(`Status · System · desktop`, `Status · Tokens · desktop`) alongside refined v2
screens (`Status · System v2 · desktop`, `Status · Tokens v2 · desktop`) reached
from the Settings menu: an underline `Tabs` bar (`System` |
`Tokens`) switches between host/daemon resource rings (`CPU`, `Memory`, `Disk
space`, aligned `Processes & runtime` table with `State` pills, and `Data root
storage` segmented bar) and monthly subscription-only token/call telemetry
(`< November 2026 >`, `Export CSV`, 4 KPIs with avg/p95 latency, search +
multi-facet `Filter bar` with active chips, sortable `@tanstack/svelte-table`
grouped view with summary footer, and `Top token sinks` breakdown).
The `Tool feed · Astryx dark` page (`953482739713`) holds the tool-feed redesign
(`Feed · now · desktop` for the earlier look, `Feed · new · desktop`/`phone`, and
the adopted `Feed · quiet · dots` grammar alongside `Feed · quiet · desktop`,
`Feed · quiet · verb tags`, `Tool row · states`, `Tool feed · groups & density`,
`Tool feed · thinking by model`, and `Icon families`). Adopted in code: full-width
chat feed and full-width composer, Lucide/file-extension icons kept for chrome and
read/edit file rows, `32 px` (`44 px` mobile) tool rows anchored by an `8 px` box
holding a `5 px` status dot (`fg-4` idle, `status-working` running, `status-failed`
failed), plain-language intent as title (`display.title` / comment / child summary),
mono target chips, always-visible durations, and every row (including the last)
closed by default except failed rows (`#2A2222` tint, error tail open).
The `Spec status · sidebar options` page (`1717986918401`) holds the options for
showing build progress of a spec (`.scratch/<slug>/issues`) in the Session list:
`A · building` and `A · idle (Specs group)` (spec row inside the Active band,
else a Specs group), `B · pinned strip`, `C · sub-line under build Session`,
and `Spec row · states`. Option C is built: `BuildLine.svelte` draws the sub-line
under the build Session's row and links to that Session's spec page; A and B are not,
see `.scratch/ticket-status-ui/decisions.md` D2.
The `Tool feed v3 · flow · Astryx dark` page (`1937030250497`) is a proposal, not built:
`Flow · desktop`/`Flow · phone` draw the whole turn (user bubble, prose, work block,
composer) with a 1 px rail that carries the status dots, a hairline fold row,
and framed output cards; `Tool output · cards` holds the read, bash, edit, grep, fetch
and agent cards, `Flow · turn states` the row, group and turn-end states. The
`Feed · quiet · dots` baseline on the `Tool feed` page stays locked beside it.
The `Execute feed · Astryx dark` page (`2117418876929`) is a proposal, not built: the
feed for execute-only mode. `Execute row · states` (`2117418876931`) sets today's titles
(`Ran 5 (.cache/ms-playwri......)`) against the intent title from the script's `# comment`
line with tool chips, a running row with the latest inner call, and a failed row open on
the trimmed traceback; `Execute row · open and fold` (`2117418877054`) holds the open row
(calls, Output card, closed `Code ›` line), the `Ran N scripts` group and the turn-end
fold; `Execute feed · desktop` and `· phone` (`2117418877179`, `2117418877464`) show a turn
on the real shell.
`Execute feed · minimal` (`2117418877616`) is the quieter proposal, modelled on Claude
desktop: while a turn runs the feed shows one live line (intent, latest call, elapsed)
replaced in place; a failed call turns it red; when the turn ends everything folds into
one `Worked for …` hairline, with the answer and diff outside the fold. The row list above
is what the hairline opens to.
The `Session right panel · editor close` page (`2164663517185`) holds `Session · desktop · Editor open` (`2164663517186`): a frameless Wickslate Editor fills the right panel with no plugin header, and the host draws a `× Close` pill at its top-right corner (`#262626`, border `#3B3B3B`, radius 10). Desktop panels slide in from the right at `--dur-standard`; phone panels appear instantly with no slide, and phones keep the header Back control.
Change the mock and the code in the same pass, and keep this file's table true.
