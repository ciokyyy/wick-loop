export function mount(shadowRoot, hostApi) {
  const wrapper = document.createElement('div');
  wrapper.className = 'smoke-app-default';
  wrapper.innerHTML = '<h2>Smoke App Default</h2><p>App home view</p>';
  shadowRoot.append(wrapper);
  const stop = hostApi?.theme?.subscribe?.((theme) => {
    wrapper.dataset.theme = theme;
  });
  return () => {
    stop?.();
    shadowRoot.replaceChildren();
  };
}
