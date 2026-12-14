import { fireEvent } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { registerWickDesignSystem } from './index';

const tags = ['wick-button', 'wick-badge', 'wick-panel', 'wick-input', 'wick-switch', 'wick-tabs', 'wick-empty-state'];

afterEach(() => {
  document.body.innerHTML = '';
});

describe('registerWickDesignSystem', () => {
  it('registers all seven tags idempotently', () => {
    registerWickDesignSystem();
    const first = tags.map((tag) => customElements.get(tag));
    expect(first.every(Boolean)).toBe(true);
    expect(() => registerWickDesignSystem()).not.toThrow();
    expect(tags.map((tag) => customElements.get(tag))).toEqual(first);
  });

  it('upgrades elements in light DOM and nested open shadow roots', () => {
    registerWickDesignSystem();
    const nested = document.createElement('div');
    const root = nested.attachShadow({ mode: 'open' });
    document.body.append(nested);
    for (const tag of tags) {
      const light = document.createElement(tag);
      document.body.append(light);
      const deep = document.createElement(tag);
      root.append(deep);
      expect(light.shadowRoot, tag).not.toBeNull();
      expect(deep.shadowRoot, tag).not.toBeNull();
    }
  });
});

describe('wick-badge', () => {
  it('renders a slotted badge part', () => {
    registerWickDesignSystem();
    const el = document.createElement('wick-badge');
    el.textContent = 'New';
    document.body.append(el);
    expect(el.shadowRoot!.querySelector('span[part="badge"] slot')).not.toBeNull();
  });
});

describe('wick-panel', () => {
  it('hides the header without content and syncs title, subtitle and actions', () => {
    registerWickDesignSystem();
    const el = document.createElement('wick-panel');
    const action = document.createElement('button');
    action.slot = 'actions';
    el.append(action);
    document.body.append(el);
    const header = el.shadowRoot!.querySelector('header')!;
    const title = el.shadowRoot!.querySelector('h2')!;
    const subtitle = el.shadowRoot!.querySelector('p')!;
    const actionSlot = el.shadowRoot!.querySelector('slot[name="actions"]')!;
    actionSlot.dispatchEvent(new Event('slotchange'));
    expect(header.hidden).toBe(false);
    expect(title.hidden).toBe(true);
    el.setAttribute('title', 'Panel');
    el.setAttribute('subtitle', 'Details');
    expect(header.hidden).toBe(false);
    expect(title.textContent).toBe('Panel');
    expect(subtitle.textContent).toBe('Details');
    action.remove();
    actionSlot.dispatchEvent(new Event('slotchange'));
    el.removeAttribute('title');
    el.removeAttribute('subtitle');
    expect(header.hidden).toBe(true);
  });

  it('hides the header on an empty panel', () => {
    registerWickDesignSystem();
    const el = document.createElement('wick-panel');
    document.body.append(el);
    expect(el.shadowRoot!.querySelector('header')!.hidden).toBe(true);
  });
});

describe('wick-empty-state', () => {
  it('syncs title and description visibility', () => {
    registerWickDesignSystem();
    const el = document.createElement('wick-empty-state');
    el.setAttribute('title', 'Nothing');
    el.setAttribute('description', 'Add one');
    document.body.append(el);
    const title = el.shadowRoot!.querySelector('h2')!;
    const description = el.shadowRoot!.querySelector('p')!;
    expect(title.textContent).toBe('Nothing');
    expect(description.textContent).toBe('Add one');
    el.removeAttribute('description');
    expect(description.hidden).toBe(true);
    el.removeAttribute('title');
    expect(title.hidden).toBe(true);
  });
});

describe('wick-input', () => {
  it('fires external input and change exactly once and syncs value', () => {
    registerWickDesignSystem();
    const el = document.createElement('wick-input') as HTMLElement & { value: string };
    el.setAttribute('value', 'a');
    document.body.append(el);
    const inner = el.shadowRoot!.querySelector('input')!;
    const onInput = vi.fn();
    const onChange = vi.fn();
    el.addEventListener('input', onInput);
    el.addEventListener('change', onChange);
    fireEvent.input(inner, { target: { value: 'b' } });
    expect(onInput).toHaveBeenCalledTimes(1);
    expect(el.value).toBe('b');
    expect(inner.value).toBe('b');
    fireEvent.change(inner, { target: { value: 'c' } });
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(el.value).toBe('c');
    el.value = 'd';
    expect(inner.value).toBe('d');
  });

  it('syncs disabled, placeholder, type, aria-label and value attributes', () => {
    registerWickDesignSystem();
    const el = document.createElement('wick-input');
    el.setAttribute('disabled', '');
    el.setAttribute('placeholder', 'Name');
    el.setAttribute('type', 'password');
    el.setAttribute('aria-label', 'Secret');
    el.setAttribute('value', 'x');
    document.body.append(el);
    const inner = el.shadowRoot!.querySelector('input')!;
    expect(inner.disabled).toBe(true);
    expect(inner.placeholder).toBe('Name');
    expect(inner.type).toBe('password');
    expect(inner.getAttribute('aria-label')).toBe('Secret');
    expect(inner.value).toBe('x');
    el.removeAttribute('disabled');
    el.setAttribute('placeholder', 'Email');
    expect(inner.disabled).toBe(false);
    expect(inner.placeholder).toBe('Email');
  });
});

describe('wick-switch', () => {
  it('toggles on click, Space and Enter and emits change', () => {
    registerWickDesignSystem();
    const el = document.createElement('wick-switch') as HTMLElement & { checked: boolean };
    document.body.append(el);
    const button = el.shadowRoot!.querySelector('button[role="switch"]')!;
    const onChange = vi.fn();
    el.addEventListener('change', onChange);
    fireEvent.click(button);
    expect(el.checked).toBe(true);
    expect(button.getAttribute('aria-checked')).toBe('true');
    fireEvent.keyDown(button, { key: ' ' });
    expect(el.checked).toBe(false);
    fireEvent.keyDown(button, { key: 'Enter' });
    expect(el.checked).toBe(true);
    expect(onChange).toHaveBeenCalledTimes(3);
    expect((onChange.mock.calls[2][0] as CustomEvent).detail).toEqual({ checked: true });
  });

  it('does not toggle while disabled', () => {
    registerWickDesignSystem();
    const el = document.createElement('wick-switch') as HTMLElement & { checked: boolean };
    el.setAttribute('disabled', '');
    document.body.append(el);
    const button = el.shadowRoot!.querySelector('button[role="switch"]') as HTMLButtonElement;
    const onChange = vi.fn();
    el.addEventListener('change', onChange);
    fireEvent.click(button);
    fireEvent.keyDown(button, { key: ' ' });
    fireEvent.keyDown(button, { key: 'Enter' });
    expect(button.disabled).toBe(true);
    expect(button.getAttribute('aria-checked')).toBe('false');
    expect(el.checked).toBe(false);
    expect(onChange).not.toHaveBeenCalled();
  });
});

describe('wick-tabs', () => {
  it('updates aria-selected and emits change from property tabs', () => {
    registerWickDesignSystem();
    const el = document.createElement('wick-tabs') as HTMLElement & { tabs: { id: string; label: string }[] };
    el.tabs = [
      { id: 'one', label: 'One' },
      { id: 'two', label: 'Two' }
    ];
    el.setAttribute('value', 'one');
    document.body.append(el);
    const buttons = [...el.shadowRoot!.querySelectorAll<HTMLButtonElement>('button[role="tab"]')];
    expect(buttons.map((b) => b.getAttribute('aria-selected'))).toEqual(['true', 'false']);
    const onChange = vi.fn();
    el.addEventListener('change', onChange);
    fireEvent.click(buttons[1]);
    expect(buttons[1].getAttribute('aria-selected')).toBe('true');
    expect(el.getAttribute('value')).toBe('two');
    expect((onChange.mock.calls[0][0] as CustomEvent).detail).toEqual({ value: 'two' });
  });

  it('parses tabs JSON attribute, ignores active tab click and warns on malformed JSON', () => {
    registerWickDesignSystem();
    const el = document.createElement('wick-tabs');
    el.setAttribute('tabs', JSON.stringify([{ id: 'a', label: 'Alpha' }, { id: 'b', label: 'Beta' }]));
    el.setAttribute('value', 'a');
    document.body.append(el);
    const buttons = [...el.shadowRoot!.querySelectorAll<HTMLButtonElement>('button[role="tab"]')];
    expect(buttons.map((b) => b.textContent)).toEqual(['Alpha', 'Beta']);
    expect(buttons.map((b) => b.getAttribute('aria-selected'))).toEqual(['true', 'false']);
    const onChange = vi.fn();
    el.addEventListener('change', onChange);
    fireEvent.click(buttons[0]);
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.click(buttons[1]);
    expect(el.getAttribute('value')).toBe('b');
    expect(onChange).toHaveBeenCalledTimes(1);
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    el.setAttribute('tabs', '{bad');
    expect(el.shadowRoot!.querySelectorAll('button[role="tab"]').length).toBe(0);
    expect(warn).toHaveBeenCalledTimes(1);
    warn.mockRestore();
  });
});

describe('wick-button', () => {
  it('suppresses clicks while disabled', () => {
    registerWickDesignSystem();
    const el = document.createElement('wick-button');
    document.body.append(el);
    const onClick = vi.fn();
    el.addEventListener('click', onClick);
    const inner = el.shadowRoot!.querySelector('button')!;
    fireEvent.click(inner);
    expect(onClick).toHaveBeenCalledTimes(1);
    el.setAttribute('disabled', '');
    fireEvent.click(inner);
    fireEvent.click(el);
    expect(onClick).toHaveBeenCalledTimes(1);
    expect(inner.disabled).toBe(true);
  });
});
