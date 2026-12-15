const WICK_STYLES = `
:host { box-sizing: border-box; font-family: var(--font-sans, system-ui, sans-serif); color: var(--fg, var(--fg-1, #ffffff)); }
*, *::before, *::after { box-sizing: border-box; }
[hidden] { display: none !important; }
button, input { font: inherit; }
:host([hidden]) { display: none; }

:host(wick-button) { display: inline-flex; }
:host(wick-button) button {
  display: inline-flex; align-items: center; justify-content: center; gap: 6px;
  border: 1px solid var(--border-strong, rgba(255,255,255,0.17));
  background: var(--surface-2, #252529); color: var(--fg, var(--fg-1, #ffffff));
  border-radius: var(--radius-sm, 6px); padding: 7px 12px; font-size: 13px; font-weight: 500;
  cursor: pointer; line-height: 1.25; transition: background-color var(--dur-instant, 100ms) var(--ease-smooth, cubic-bezier(0.22, 1, 0.36, 1)), border-color var(--dur-instant, 100ms) var(--ease-smooth, cubic-bezier(0.22, 1, 0.36, 1)), transform var(--dur-instant, 100ms) var(--ease-smooth, cubic-bezier(0.22, 1, 0.36, 1));
}
:host(wick-button) button:hover:not(:disabled) { background: var(--surface-3, #323238); }
:host(wick-button) button:focus-visible { outline: 2px solid var(--ring, #b4b4be); outline-offset: 1px; }
:host(wick-button[variant="primary"]) button { background: var(--accent, var(--brand, #f1f1f1)); color: var(--on-accent, #111111); border-color: transparent; }
:host(wick-button[variant="primary"]) button:hover:not(:disabled) { background: var(--brand-strong, #e3e3e3); }
:host(wick-button[variant="ghost"]) button { background: transparent; border-color: transparent; color: var(--fg, var(--fg-1, #ffffff)); }
:host(wick-button[variant="ghost"]) button:hover:not(:disabled) { background: var(--surface-3, #323238); }
:host(wick-button[variant="danger"]) button { background: var(--danger, var(--status-failed, #ff9890)); color: var(--on-accent, #111111); border-color: transparent; }
:host(wick-button[variant="danger"]) button:hover:not(:disabled) { background: var(--danger, var(--status-failed, #ff9890)); filter: brightness(0.92); }
:host(wick-button[size="sm"]) button { padding: 4px 8px; font-size: 12px; }
:host(wick-button) button:disabled { cursor: not-allowed; border-color: var(--border, rgba(255,255,255,0.09)); background: var(--surface-1, #1c1c1f); color: var(--fg-disabled, #73737c); }
:host(wick-button) button:active:not(:disabled) { transform: scale(0.96); }

:host(wick-badge) { display: inline-flex; }
:host(wick-badge) span { display: inline-flex; align-items: center; padding: 2px 8px; border-radius: 999px; font-size: 11px; font-weight: 600; line-height: 1.5; border: 1px solid var(--border, rgba(255,255,255,0.09)); background: var(--surface-3, #323238); color: var(--fg-muted, var(--fg-3, #a1a1aa)); }
:host(wick-badge[tone="accent"]) span { background: var(--accent-soft, rgba(255,255,255,0.12)); color: var(--accent, var(--brand, #f1f1f1)); border-color: transparent; }
:host(wick-badge[tone="ok"]) span { background: color-mix(in srgb, var(--ok, var(--status-done, #90ca90)) 18%, transparent); color: var(--ok, var(--status-done, #90ca90)); border-color: transparent; }
:host(wick-badge[tone="warn"]) span { background: color-mix(in srgb, var(--warn, var(--status-needs, #e2b623)) 18%, transparent); color: var(--warn, var(--status-needs, #e2b623)); border-color: transparent; }
:host(wick-badge[tone="danger"]) span { background: color-mix(in srgb, var(--danger, var(--status-failed, #ff9890)) 18%, transparent); color: var(--danger, var(--status-failed, #ff9890)); border-color: transparent; }

:host(wick-panel) { display: block; }
:host(wick-panel) section { display: block; background: var(--surface-1, #1c1c1f); border: 1px solid var(--border, rgba(255,255,255,0.09)); border-radius: var(--radius-md, 10px); overflow: hidden; box-shadow: var(--shadow-card, 0 1px 2px rgba(0,0,0,0.35), 0 12px 32px rgba(0,0,0,0.28)); }
:host(wick-panel) header { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; padding: 12px 14px; border-bottom: 1px solid var(--border, rgba(255,255,255,0.09)); }
:host(wick-panel) h2 { margin: 0; font-size: 14px; font-weight: 600; color: var(--fg, var(--fg-1, #ffffff)); }
:host(wick-panel) p { margin: 3px 0 0; font-size: 12px; color: var(--fg-muted, var(--fg-3, #a1a1aa)); }
:host(wick-panel) .body { padding: 14px; }

:host(wick-input) { display: block; width: 100%; }
:host(wick-input) input { width: 100%; box-sizing: border-box; padding: 7px 10px; border-radius: var(--radius-sm, 6px); border: 1px solid var(--border-strong, rgba(255,255,255,0.17)); background: var(--surface-0, #141416); color: var(--fg, var(--fg-1, #ffffff)); font-size: 13px; outline: none; }
:host(wick-input) input::placeholder { color: var(--fg-dim, var(--fg-4, #9898a2)); }
:host(wick-input) input:focus-visible { border-color: var(--brand, #f1f1f1); box-shadow: 0 0 0 1px var(--ring, #b4b4be); }
:host(wick-input) input:disabled { cursor: not-allowed; border-color: var(--border, rgba(255,255,255,0.09)); background: var(--surface-1, #1c1c1f); color: var(--fg-disabled, #73737c); }

:host(wick-switch) { display: inline-flex; }
:host(wick-switch) button { position: relative; display: inline-flex; align-items: center; width: 38px; height: 22px; border-radius: 999px; border: 1px solid var(--border-strong, rgba(255,255,255,0.17)); background: var(--track, #5a5e66); padding: 2px; cursor: pointer; transition: background-color var(--dur-instant, 100ms) var(--ease-smooth, cubic-bezier(0.22, 1, 0.36, 1)); }
:host(wick-switch) button:focus-visible { outline: 2px solid var(--ring, #b4b4be); outline-offset: 2px; }
:host(wick-switch[checked]) button { background: var(--accent, var(--brand, #f1f1f1)); }
:host(wick-switch) button span { width: 16px; height: 16px; border-radius: 50%; background: var(--surface-0, #141416); transform: translateX(0); transition: transform var(--dur-instant, 100ms) var(--ease-smooth, cubic-bezier(0.22, 1, 0.36, 1)); }
:host(wick-switch[checked]) button span { transform: translateX(16px); background: var(--on-accent, #111111); }
:host(wick-switch) button:disabled { cursor: not-allowed; background: var(--surface-1, #1c1c1f); border-color: var(--border, rgba(255,255,255,0.09)); }
:host(wick-switch) button:disabled span { background: var(--fg-disabled, #73737c); }

:host(wick-tabs) { display: inline-flex; }
:host(wick-tabs) .tablist { display: inline-flex; align-items: center; gap: 4px; padding: 3px; border-radius: var(--radius-sm, 6px); background: var(--surface-2, #252529); }
:host(wick-tabs) button { border: 0; background: transparent; color: var(--fg-muted, var(--fg-3, #a1a1aa)); border-radius: var(--radius-sm, 6px); padding: 5px 10px; font-size: 12px; cursor: pointer; }
:host(wick-tabs) button:focus-visible { outline: 2px solid var(--ring, #b4b4be); outline-offset: -2px; }
:host(wick-tabs) button[aria-selected="true"] { background: var(--surface-3, #323238); color: var(--fg, var(--fg-1, #ffffff)); font-weight: 600; }

:host(wick-empty-state) { display: block; }
:host(wick-empty-state) div { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; padding: 24px 16px; text-align: center; border: 1px dashed var(--border-strong, rgba(255,255,255,0.17)); border-radius: var(--radius-md, 10px); background: var(--surface-1, #1c1c1f); }
:host(wick-empty-state) h2 { margin: 0; font-size: 14px; color: var(--fg, var(--fg-1, #ffffff)); }
:host(wick-empty-state) p { margin: 0; font-size: 12px; color: var(--fg-muted, var(--fg-3, #a1a1aa)); }
`;

let sharedSheet: CSSStyleSheet | null | undefined;

function wickStyleSheet(): CSSStyleSheet | null {
  if (sharedSheet !== undefined) return sharedSheet;
  try {
    const next = new CSSStyleSheet();
    next.replaceSync(WICK_STYLES);
    sharedSheet = next;
  } catch {
    sharedSheet = null;
  }
  return sharedSheet;
}

export function applyWickStyles(root: ShadowRoot) {
  const sheet = wickStyleSheet();
  if (sheet) {
    try {
      root.adoptedStyleSheets = [sheet];
      return;
    } catch {}
  }
  const style = document.createElement('style');
  style.textContent = WICK_STYLES;
  root.append(style);
}
