export function mount(shadowRoot, hostApi) {
  const root = document.createElement('div');
  root.className = 'smoke-app-custom';
  root.innerHTML = `
    <style>
      .smoke-app-custom { display: flex; flex-direction: column; gap: 14px; min-height: 100%; padding: 16px; overflow: auto; background: var(--surface-0, #090a0f); color: var(--fg-1, #f3f4f8); font-family: var(--font-sans, system-ui, sans-serif); box-sizing: border-box; }
      .custom-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; flex-wrap: wrap; }
      .custom-head h1 { margin: 0; font-size: 18px; line-height: 1.2; letter-spacing: -0.01em; }
      .custom-head p { margin: 4px 0 0; color: var(--fg-3, #a4acc6); font-size: 12px; }
      .custom-badge { border: 1px solid var(--border, rgba(255,255,255,0.08)); border-radius: 999px; padding: 4px 9px; color: var(--fg-3, #a4acc6); font-family: var(--font-mono, monospace); font-size: 10px; text-transform: uppercase; letter-spacing: 0.08em; }
      .custom-grid { display: grid; grid-template-columns: minmax(0, 240px) minmax(0, 1fr); gap: 14px; align-items: start; }
      .custom-card { display: flex; flex-direction: column; gap: 10px; min-width: 0; border: 1px solid var(--border, rgba(255,255,255,0.08)); border-radius: var(--radius-md, 12px); background: var(--surface-2, #161a27); padding: 12px; box-sizing: border-box; }
      .custom-label { font-family: var(--font-mono, monospace); font-size: 10px; letter-spacing: 0.08em; text-transform: uppercase; color: var(--fg-4, #8d94ad); }
      .custom-main { background: transparent; border: 0; padding: 0; }
      .custom-view { display: flex; min-width: 0; min-height: 300px; }
      .custom-view > * { flex: 1 1 auto; }
      .custom-row { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 14px; min-width: 0; }
      .custom-sub { display: flex; flex-direction: column; gap: 8px; min-width: 0; border: 1px solid var(--border, rgba(255,255,255,0.08)); border-radius: var(--radius-md, 12px); background: var(--surface-2, #161a27); padding: 12px; box-sizing: border-box; }
      .custom-feed { display: flex; min-height: 150px; max-height: 220px; }
      .custom-feed > * { flex: 1 1 auto; }
      .custom-composer > * { width: 100%; }
      [part="session-list"] { max-height: 260px; }
      [part="session-row"] { border: 1px solid transparent; }
      [part="new-session-button"] { width: 100%; }
      [part="session-view"] { min-height: 300px; max-height: 430px; }
      @media (max-width: 720px) {
        .smoke-app-custom { padding: 12px; }
        .custom-grid, .custom-row { grid-template-columns: minmax(0, 1fr); }
        .custom-view { min-height: 240px; }
        .custom-row { order: 1; }
      }
    </style>
    <header class="custom-head">
      <div><h1>Smoke App Custom</h1><p>Custom layout built from Wick host blocks</p></div>
      <span class="custom-badge">custom layout</span>
    </header>
    <div class="custom-grid">
      <section class="custom-card">
        <div class="custom-label">New Session Button</div>
        <div data-block="newSessionButton"></div>
        <div class="custom-label">Session List</div>
        <div data-block="sessionList"></div>
      </section>
      <section class="custom-main">
        <div class="custom-card">
          <div class="custom-label">Session View</div>
          <div data-block="sessionView" class="custom-view"></div>
        </div>
        <div class="custom-row" style="margin-top: 14px">
          <section class="custom-sub">
            <div class="custom-label">Feed</div>
            <div data-block="feed" class="custom-feed"></div>
          </section>
          <section class="custom-sub">
            <div class="custom-label">Composer</div>
            <div data-block="composer" class="custom-composer"></div>
          </section>
        </div>
      </section>
    </div>`;
  shadowRoot.append(root);

  const cleanups = [];
  if (hostApi?.blocks?.mount) {
    const mounts = [
      ['newSessionButton', { label: 'New post idea' }],
      ['sessionList', { label: 'App Sessions', showHeader: true, placeholder: 'No app sessions yet.' }],
      ['sessionView', { showHeader: true, placeholder: 'No messages yet.', composerLabel: 'Send' }],
      ['feed', { placeholder: 'No messages yet.' }],
      ['composer', { placeholder: 'Write a message…', label: 'Send' }]
    ];
    for (const [kind, props] of mounts) {
      const target = root.querySelector(`[data-block="${kind}"]`);
      if (target) cleanups.push(hostApi.blocks.mount(target, kind, props));
    }
  } else {
    const fallback = document.createElement('div');
    fallback.innerHTML = '<h2>Smoke App Custom</h2><p>Custom layout shell</p>';
    root.append(fallback);
  }
  return () => {
    for (const stop of cleanups) stop?.();
    shadowRoot.replaceChildren();
  };
}
