import blocksCss from './blocks.css?inline';

export const WICK_BLOCKS_STYLES = blocksCss;
export const WICK_STYLES = `
:host { box-sizing: border-box; font-family: var(--font-sans, "IBM Plex Sans", system-ui, sans-serif); color: var(--fg-1, #f3f4f8); }
*, *::before, *::after { box-sizing: border-box; }
[hidden] { display: none !important; }
button, input { font: inherit; }
:host([hidden]) { display: none; }

:host(wick-button) { display: inline-flex; }
:host(wick-button) button {
  display: inline-flex; align-items: center; justify-content: center; gap: 6px;
  border: 1px solid var(--border-strong, rgba(255, 255, 255, 0.14));
  background: var(--surface-2, #161a27); color: var(--fg-1, #f3f4f8);
  box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.06);
  border-radius: var(--radius-sm, 8px); padding: 7px 12px; font-size: 13px; font-weight: 500;
  cursor: pointer; line-height: 1.25; transition: background-color var(--dur-micro, 90ms) var(--ease-out-expo, cubic-bezier(0.16, 1, 0.3, 1)), border-color var(--dur-micro, 90ms) var(--ease-out-expo, cubic-bezier(0.16, 1, 0.3, 1)), transform var(--dur-micro, 90ms) var(--ease-out-expo, cubic-bezier(0.16, 1, 0.3, 1));
}
:host(wick-button) button:hover:not(:disabled) { background: var(--surface-3, #1e2334); }
:host(wick-button) button:focus-visible { outline: 2px solid var(--ring, #eb5324); outline-offset: 2px; box-shadow: 0 0 0 3px var(--accent-local-soft, rgb(235 83 36 / 0.14)); }
:host(wick-button[variant="primary"]) button { background: var(--brand, #eb5324); color: var(--brand-fg, #090a0f); border-color: transparent; }
:host(wick-button[variant="primary"]) button:hover:not(:disabled) { background: var(--brand-strong, #ef6a40); }
:host(wick-button[variant="ghost"]) button { background: transparent; border-color: transparent; color: var(--fg-1, #f3f4f8); box-shadow: none; }
:host(wick-button[variant="ghost"]) button:hover:not(:disabled) { background: var(--surface-3, #1e2334); }
:host(wick-button[variant="danger"]) button { background: var(--status-failed, #f87171); color: var(--brand-fg, #090a0f); border-color: transparent; }
:host(wick-button[variant="danger"]) button:hover:not(:disabled) { background: var(--status-failed, #f87171); filter: brightness(0.92); }
:host(wick-button[size="sm"]) button { padding: 4px 8px; font-size: 12px; }
:host(wick-button) button:disabled { cursor: not-allowed; border-color: var(--border, rgb(255 255 255 / 0.08)); background: var(--surface-1, #0f121b); color: var(--fg-disabled, #6d748d); box-shadow: none; }
:host(wick-button) button:active:not(:disabled) { transform: scale(0.95); }

:host(wick-badge) { display: inline-flex; }
:host(wick-badge) span { display: inline-flex; align-items: center; padding: 2px 8px; border-radius: 999px; font-family: var(--font-mono, "IBM Plex Mono", ui-monospace, monospace); font-size: 11px; font-weight: 500; line-height: 1.5; border: 1px solid var(--border, rgb(255 255 255 / 0.08)); background: var(--surface-3, #1e2334); color: var(--fg-3, #a4acc6); }
:host(wick-badge[tone="accent"]) span { background: var(--accent-local-soft, rgb(235 83 36 / 0.14)); color: var(--brand, #eb5324); border-color: transparent; }
:host(wick-badge[tone="ok"]) span { background: color-mix(in srgb, var(--status-done, #3ecf8e) 18%, transparent); color: var(--status-done, #3ecf8e); border-color: transparent; }
:host(wick-badge[tone="warn"]) span { background: color-mix(in srgb, var(--status-needs, #f59e0b) 18%, transparent); color: var(--status-needs, #f59e0b); border-color: transparent; }
:host(wick-badge[tone="danger"]) span { background: color-mix(in srgb, var(--status-failed, #f87171) 18%, transparent); color: var(--status-failed, #f87171); border-color: transparent; }

:host(wick-panel) { display: block; }
:host(wick-panel) section { display: block; background: var(--surface-1, #0f121b); border: 1px solid var(--border, rgb(255 255 255 / 0.08)); border-radius: var(--radius-md, 12px); overflow: hidden; box-shadow: var(--shadow-card, 0 1px 2px rgb(0 0 0 / 0.35), inset 0 1px 0 rgb(255 255 255 / 0.05), 0 12px 32px rgb(0 0 0 / 0.28)); }
:host(wick-panel) header { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; padding: 12px 14px; border-bottom: 1px solid var(--border, rgb(255 255 255 / 0.08)); }
:host(wick-panel) h2 { margin: 0; font-family: var(--font-display, "Space Grotesk", system-ui, sans-serif); font-size: 14px; font-weight: 600; letter-spacing: -0.01em; color: var(--fg-1, #f3f4f8); }
:host(wick-panel) p { margin: 3px 0 0; font-size: 12px; color: var(--fg-3, #a4acc6); }
:host(wick-panel) .body { padding: 14px; }

:host(wick-input) { display: block; width: 100%; }
:host(wick-input) input { width: 100%; box-sizing: border-box; padding: 7px 10px; border-radius: var(--radius-sm, 8px); border: 1px solid var(--border-strong, rgba(255, 255, 255, 0.14)); background: var(--surface-0, #090a0f); color: var(--fg-1, #f3f4f8); font-size: 13px; outline: none; }
:host(wick-input) input::placeholder { color: var(--fg-4, #8d94ad); }
:host(wick-input) input:focus-visible { border-color: var(--brand, #eb5324); box-shadow: 0 0 0 3px var(--accent-local-soft, rgb(235 83 36 / 0.14)); }
:host(wick-input) input:disabled { cursor: not-allowed; border-color: var(--border, rgb(255 255 255 / 0.08)); background: var(--surface-1, #0f121b); color: var(--fg-disabled, #6d748d); }

:host(wick-switch) { display: inline-flex; }
:host(wick-switch) button { position: relative; display: inline-flex; align-items: center; width: 38px; height: 22px; border-radius: 999px; border: 1px solid var(--border-strong, rgba(255, 255, 255, 0.14)); background: var(--track, #5a5e66); padding: 2px; cursor: pointer; transition: background-color var(--dur-base, 200ms) var(--ease-out-expo, cubic-bezier(0.16, 1, 0.3, 1)); }
:host(wick-switch) button:focus-visible { outline: 2px solid var(--ring, #eb5324); outline-offset: 2px; box-shadow: 0 0 0 3px var(--accent-local-soft, rgb(235 83 36 / 0.14)); }
:host(wick-switch[checked]) button { background: var(--brand, #eb5324); }
:host(wick-switch) button span { width: 16px; height: 16px; border-radius: 50%; background: var(--surface-0, #090a0f); box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.4); transform: translateX(0); transition: transform var(--dur-base, 200ms) var(--ease-out-expo, cubic-bezier(0.16, 1, 0.3, 1)); }
:host(wick-switch[checked]) button span { transform: translateX(16px); background: var(--brand-fg, #090a0f); }
:host(wick-switch) button:disabled { cursor: not-allowed; background: var(--surface-1, #0f121b); border-color: var(--border, rgb(255 255 255 / 0.08)); }
:host(wick-switch) button:disabled span { background: var(--fg-disabled, #6d748d); }

:host(wick-tabs) { display: inline-flex; }
:host(wick-tabs) .tablist { display: inline-flex; align-items: center; gap: 4px; padding: 3px; border-radius: var(--radius-sm, 8px); background: var(--surface-2, #161a27); border: 1px solid var(--border, rgb(255 255 255 / 0.08)); }
:host(wick-tabs) button { border: 0; background: transparent; color: var(--fg-3, #a4acc6); border-radius: 6px; padding: 5px 10px; font-size: 12px; cursor: pointer; transition: color var(--dur-micro, 90ms) var(--ease-out-expo, cubic-bezier(0.16, 1, 0.3, 1)), background-color var(--dur-micro, 90ms) var(--ease-out-expo, cubic-bezier(0.16, 1, 0.3, 1)); }
:host(wick-tabs) button:focus-visible { outline: 2px solid var(--ring, #eb5324); outline-offset: -2px; }
:host(wick-tabs) button[aria-selected="true"] { background: var(--surface-3, #1e2334); color: var(--fg-1, #f3f4f8); font-weight: 600; }

:host(wick-empty-state) { display: block; }
:host(wick-empty-state) div { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; padding: 24px 16px; text-align: center; border: 1px dashed var(--border-strong, rgba(255, 255, 255, 0.14)); border-radius: var(--radius-md, 12px); background: var(--surface-1, #0f121b); }
:host(wick-empty-state) h2 { margin: 0; font-family: var(--font-display, "Space Grotesk", system-ui, sans-serif); font-size: 14px; color: var(--fg-1, #f3f4f8); }
:host(wick-empty-state) p { margin: 0; font-size: 12px; color: var(--fg-3, #a4acc6); }
`;

let sharedSheet: CSSStyleSheet | null | undefined;
let blocksSheet: CSSStyleSheet | null | undefined;

function makeSheet(source: string): CSSStyleSheet | null {
  try {
    const next = new CSSStyleSheet();
    next.replaceSync(source);
    return next;
  } catch {
    return null;
  }
}

function wickStyleSheet(): CSSStyleSheet | null {
  if (sharedSheet === undefined) sharedSheet = makeSheet(WICK_STYLES);
  return sharedSheet;
}

function wickBlocksSheet(): CSSStyleSheet | null {
  if (blocksSheet === undefined) blocksSheet = makeSheet(WICK_BLOCKS_STYLES);
  return blocksSheet;
}

export function applyWickStyles(root: ShadowRoot, extraSheets: CSSStyleSheet[] = []) {
  const base = wickStyleSheet();
  const blocks = wickBlocksSheet();
  if (base && blocks) {
    try {
      const merged: CSSStyleSheet[] = [];
      for (const sheet of [...(root.adoptedStyleSheets ?? []), ...extraSheets, base, blocks]) {
        if (!merged.includes(sheet)) merged.push(sheet);
      }
      root.adoptedStyleSheets = merged;
      return;
    } catch {}
  }
  for (const [key, source] of [['wick-styles', WICK_STYLES], ['wick-blocks', WICK_BLOCKS_STYLES]] as const) {
    if (root.querySelector(`style[data-wick-style="${key}"]`)) continue;
    const style = document.createElement('style');
    style.dataset.wickStyle = key;
    style.textContent = source;
    root.append(style);
  }
}
