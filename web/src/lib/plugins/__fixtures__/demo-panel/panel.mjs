// @ts-nocheck
const moduleUrl = new URL(import.meta.url);
const version = moduleUrl.searchParams.get('v') ?? '1';
const failRequested = () =>
  moduleUrl.searchParams.has('fail') || new URL(window.location.href).searchParams.has('fail');

export function mount(shadowRoot, hostApi) {
  if (failRequested()) throw new Error('Demo panel failed to mount');
  shadowRoot.innerHTML = `
    <wick-panel title="Demo Inspector" subtitle="Plugin version ${version}">
      <div class="inspector">
        <wick-input aria-label="Demo note" placeholder="Type a note"></wick-input>
        <wick-button variant="primary">Add to composer</wick-button>
      </div>
    </wick-panel>
  `;
  const panel = shadowRoot.querySelector('wick-panel');
  const stopTheme = hostApi.theme.subscribe((theme) => {
    panel.dataset.theme = theme;
  });
  const input = shadowRoot.querySelector('wick-input');
  const button = shadowRoot.querySelector('wick-button');
  const onClick = () => {
    hostApi.composer.addContext({
      id: 'demo-panel.selection',
      label: 'Demo selection',
      content: input.value || 'Selected element'
    });
  };
  button.addEventListener('click', onClick);
  return () => {
    stopTheme();
    button.removeEventListener('click', onClick);
    shadowRoot.replaceChildren();
  };
}
