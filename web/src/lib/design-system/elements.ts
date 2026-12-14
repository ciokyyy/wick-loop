import { applyWickStyles } from './styles';

type WickTab = { id: string; label: string };
const BaseElement = (typeof HTMLElement === 'undefined' ? class {} : HTMLElement) as typeof HTMLElement;

function setText(el: HTMLElement, value: string | null) {
  el.textContent = value ?? '';
  el.hidden = !value;
}

function parseTabs(value: string | null): WickTab[] {
  try {
    const parsed = JSON.parse(value ?? '[]');
    return Array.isArray(parsed) ? parsed : [];
  } catch (error) {
    console.warn('wick-tabs: invalid tabs JSON', value, error);
    return [];
  }
}

class WickButton extends BaseElement {
  static observedAttributes = ['disabled'];
  private button: HTMLButtonElement;

  constructor() {
    super();
    const root = this.attachShadow({ mode: 'open', delegatesFocus: true });
    applyWickStyles(root);
    const button = document.createElement('button');
    button.type = 'button';
    button.setAttribute('part', 'button');
    button.append(document.createElement('slot'));
    root.append(button);
    this.button = button;
    this.addEventListener('click', (event) => {
      if (!this.hasAttribute('disabled')) return;
      event.preventDefault();
      event.stopImmediatePropagation();
    });
  }

  connectedCallback() {
    this.sync();
  }

  attributeChangedCallback() {
    this.sync();
  }

  private sync() {
    this.button.disabled = this.hasAttribute('disabled');
  }
}

class WickBadge extends BaseElement {
  constructor() {
    super();
    const root = this.attachShadow({ mode: 'open' });
    applyWickStyles(root);
    const span = document.createElement('span');
    span.setAttribute('part', 'badge');
    span.append(document.createElement('slot'));
    root.append(span);
  }
}

class WickPanel extends BaseElement {
  static observedAttributes = ['title', 'subtitle'];
  private header: HTMLElement;
  private titleEl: HTMLHeadingElement;
  private subtitleEl: HTMLParagraphElement;
  private actionSlot: HTMLSlotElement;

  constructor() {
    super();
    const root = this.attachShadow({ mode: 'open' });
    applyWickStyles(root);
    const section = document.createElement('section');
    section.setAttribute('part', 'panel');
    const header = document.createElement('header');
    header.setAttribute('part', 'header');
    const heading = document.createElement('div');
    const titleEl = document.createElement('h2');
    titleEl.setAttribute('part', 'title');
    const subtitleEl = document.createElement('p');
    subtitleEl.setAttribute('part', 'subtitle');
    heading.append(titleEl, subtitleEl);
    const actions = document.createElement('div');
    actions.setAttribute('part', 'actions');
    const actionSlot = document.createElement('slot');
    actionSlot.name = 'actions';
    actions.append(actionSlot);
    header.append(heading, actions);
    const body = document.createElement('div');
    body.className = 'body';
    body.setAttribute('part', 'body');
    body.append(document.createElement('slot'));
    section.append(header, body);
    root.append(section);
    this.header = header;
    this.titleEl = titleEl;
    this.subtitleEl = subtitleEl;
    this.actionSlot = actionSlot;
    actionSlot.addEventListener('slotchange', () => this.sync());
  }

  connectedCallback() {
    this.sync();
  }

  attributeChangedCallback() {
    this.sync();
  }

  private sync() {
    const title = this.getAttribute('title');
    const subtitle = this.getAttribute('subtitle');
    setText(this.titleEl, title);
    setText(this.subtitleEl, subtitle);
    this.header.hidden = !title && !subtitle && this.actionSlot.assignedElements().length === 0;
  }
}

class WickInput extends BaseElement {
  static observedAttributes = ['value', 'placeholder', 'disabled', 'type', 'aria-label'];
  private input: HTMLInputElement;

  constructor() {
    super();
    const root = this.attachShadow({ mode: 'open', delegatesFocus: true });
    applyWickStyles(root);
    const input = document.createElement('input');
    input.setAttribute('part', 'input');
    root.append(input);
    this.input = input;
    input.addEventListener('input', (event) => {
      event.stopPropagation();
      this.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
    });
    input.addEventListener('change', (event) => {
      event.stopPropagation();
      this.dispatchEvent(new Event('change', { bubbles: true, composed: true }));
    });
  }

  get value(): string {
    return this.input.value;
  }

  set value(next: string) {
    this.input.value = next;
  }

  connectedCallback() {
    this.sync();
  }

  attributeChangedCallback(name: string) {
    if (name === 'value') {
      const next = this.getAttribute('value') ?? '';
      if (this.input.value !== next) this.input.value = next;
      return;
    }
    this.sync();
  }

  private sync() {
    this.input.placeholder = this.getAttribute('placeholder') ?? '';
    this.input.disabled = this.hasAttribute('disabled');
    this.input.type = this.getAttribute('type') ?? 'text';
    const label = this.getAttribute('aria-label');
    if (label) this.input.setAttribute('aria-label', label);
    else this.input.removeAttribute('aria-label');
    const value = this.getAttribute('value');
    if (value !== null && this.input.value !== value) this.input.value = value;
  }
}

class WickSwitch extends BaseElement {
  static observedAttributes = ['checked', 'disabled', 'aria-label'];
  private button: HTMLButtonElement;

  constructor() {
    super();
    const root = this.attachShadow({ mode: 'open' });
    applyWickStyles(root);
    const button = document.createElement('button');
    button.type = 'button';
    button.setAttribute('part', 'switch');
    button.setAttribute('role', 'switch');
    const knob = document.createElement('span');
    knob.setAttribute('part', 'knob');
    button.append(knob);
    root.append(button);
    this.button = button;
    button.addEventListener('click', () => this.toggle());
    button.addEventListener('keydown', (event) => {
      if (event.key !== ' ' && event.key !== 'Enter') return;
      event.preventDefault();
      this.toggle();
    });
  }

  get checked(): boolean {
    return this.hasAttribute('checked');
  }

  set checked(next: boolean) {
    this.toggleAttribute('checked', next);
  }

  connectedCallback() {
    this.sync();
  }

  attributeChangedCallback() {
    this.sync();
  }

  private toggle() {
    if (this.hasAttribute('disabled')) return;
    const checked = !this.checked;
    this.toggleAttribute('checked', checked);
    this.dispatchEvent(new CustomEvent('change', { bubbles: true, composed: true, detail: { checked } }));
  }

  private sync() {
    this.button.disabled = this.hasAttribute('disabled');
    this.button.setAttribute('aria-checked', String(this.checked));
    const label = this.getAttribute('aria-label');
    if (label) this.button.setAttribute('aria-label', label);
    else this.button.removeAttribute('aria-label');
  }
}

class WickTabs extends BaseElement {
  static observedAttributes = ['value', 'tabs'];
  private list: HTMLDivElement;
  private items: WickTab[] = [];

  constructor() {
    super();
    const root = this.attachShadow({ mode: 'open' });
    applyWickStyles(root);
    this.list = document.createElement('div');
    this.list.className = 'tablist';
    this.list.setAttribute('part', 'tablist');
    this.list.setAttribute('role', 'tablist');
    root.append(this.list);
  }

  get tabs(): WickTab[] { return this.items; }
  set tabs(next: WickTab[]) { this.items = Array.isArray(next) ? next : []; this.render(); }
  get value(): string { return this.getAttribute('value') ?? ''; }
  set value(next: string) { this.setAttribute('value', next); }
  connectedCallback() { this.render(); }

  attributeChangedCallback(name: string, _old: string | null, value: string | null) {
    if (name === 'tabs') this.items = parseTabs(value);
    if (name === 'tabs') this.render();
    else this.updateSelected();
  }

  private render() {
    this.list.replaceChildren();
    for (const tab of this.items) this.appendTab(tab);
  }

  private appendTab(tab: WickTab) {
    const button = document.createElement('button');
    button.type = 'button';
    button.setAttribute('role', 'tab');
    button.setAttribute('part', 'tab');
    button.dataset.id = tab.id;
    button.textContent = tab.label;
    button.setAttribute('aria-selected', String(tab.id === this.value));
    button.addEventListener('click', () => this.select(tab.id));
    this.list.append(button);
  }

  private updateSelected() {
    for (const button of this.list.querySelectorAll<HTMLButtonElement>('button')) {
      button.setAttribute('aria-selected', String(button.dataset.id === this.value));
    }
  }

  private select(id: string) {
    if (this.value === id) return;
    this.setAttribute('value', id);
    this.updateSelected();
    this.dispatchEvent(new CustomEvent('change', { bubbles: true, composed: true, detail: { value: id } }));
  }
}

class WickEmptyState extends BaseElement {
  static observedAttributes = ['title', 'description'];
  private titleEl: HTMLHeadingElement;
  private descriptionEl: HTMLParagraphElement;

  constructor() {
    super();
    const root = this.attachShadow({ mode: 'open' });
    applyWickStyles(root);
    const wrapper = document.createElement('div');
    wrapper.setAttribute('part', 'empty');
    const titleEl = document.createElement('h2');
    titleEl.setAttribute('part', 'title');
    const descriptionEl = document.createElement('p');
    descriptionEl.setAttribute('part', 'description');
    wrapper.append(titleEl, descriptionEl, document.createElement('slot'));
    root.append(wrapper);
    this.titleEl = titleEl;
    this.descriptionEl = descriptionEl;
  }

  connectedCallback() {
    this.sync();
  }

  attributeChangedCallback() {
    this.sync();
  }

  private sync() {
    setText(this.titleEl, this.getAttribute('title'));
    setText(this.descriptionEl, this.getAttribute('description'));
  }
}

const DEFINITIONS: [string, CustomElementConstructor][] = [
  ['wick-button', WickButton],
  ['wick-badge', WickBadge],
  ['wick-panel', WickPanel],
  ['wick-input', WickInput],
  ['wick-switch', WickSwitch],
  ['wick-tabs', WickTabs],
  ['wick-empty-state', WickEmptyState]
];

export function registerWickDesignSystem() {
  if (typeof window === 'undefined' || typeof customElements === 'undefined') return;
  for (const [tag, ctor] of DEFINITIONS) {
    if (!customElements.get(tag)) customElements.define(tag, ctor);
  }
}
