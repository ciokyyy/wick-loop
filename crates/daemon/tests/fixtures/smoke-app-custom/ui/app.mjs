export function mount(shadowRoot, hostApi) {
  const root = document.createElement('div');
  root.className = 'smoke-app-custom';
  root.style.display = 'grid';
  root.style.gap = '12px';
  root.style.padding = '12px';
  shadowRoot.append(root);

  const cleanups = [];
  if (hostApi?.blocks?.mount) {
    const newBtn = document.createElement('div');
    const list = document.createElement('div');
    const view = document.createElement('div');
    const feed = document.createElement('div');
    const composer = document.createElement('div');
    root.append(newBtn, list, view, feed, composer);
    cleanups.push(hostApi.blocks.mount(newBtn, { kind: 'newSessionButton' }));
    cleanups.push(hostApi.blocks.mount(list, { kind: 'sessionList' }));
    cleanups.push(hostApi.blocks.mount(view, { kind: 'sessionView' }));
    cleanups.push(hostApi.blocks.mount(feed, { kind: 'feed' }));
    cleanups.push(hostApi.blocks.mount(composer, { kind: 'composer' }));
  } else {
    root.innerHTML = '<h2>Smoke App Custom</h2><p>Custom layout shell</p>';
  }
  return () => {
    for (const stop of cleanups) stop?.();
    shadowRoot.replaceChildren();
  };
}
