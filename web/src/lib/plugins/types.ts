import type { Component } from 'svelte';
import { resolveIcon, type IconName } from './icons';
import type { View } from '$lib/route';
export { resolveIcon };
export type { IconName };

export type SlotName =
  | 'sidebar.nav'
  | 'page.view'
  | 'session.header.actions'
  | 'session.rightPanel'
  | 'session.composer.actions'
  | 'session.composer.context'
  | 'project.tabs'
  | 'settings.tabs'
  | 'commandPalette.commands';

type PanelDefaultWidth = number | `${number}%`;

export function parsePanelPercent(value: unknown): number | null {
  if (typeof value !== 'string') return null;
  const match = /^(\d+(?:\.\d+)?)%$/.exec(value.trim());
  if (!match) return null;
  const pct = Number(match[1]);
  return Number.isFinite(pct) && pct > 0 && pct <= 100 ? pct : null;
}

export interface SlotItemBase {
  id: string;
  pluginId: string;
  order: number;
  when?: () => boolean;
}

export interface SidebarNavItem extends SlotItemBase {
  label: string;
  icon: IconName;
  view?: View;
  href?: (projectId: string | null) => string;
  open?: () => void;
  badge?: () => string | null;
}

interface PageViewItem extends SlotItemBase {
  view: string;
  title: string;
  component?: Component<any>;
  externalPluginId?: string;
  entry?: string;
  css?: string;
}

export interface ActionSlotItem extends SlotItemBase {
  label: string;
  icon: IconName;
  active?: () => boolean;
  run: () => void;
}

export interface RightPanelItem extends SlotItemBase {
  title: string;
  icon: IconName;
  defaultWidth?: PanelDefaultWidth;
  mobile?: 'tab';
  frameless?: boolean;
  component?: Component<any>;
  externalPluginId?: string;
  entry?: string;
  css?: string;
}

export interface TabSlotItem extends SlotItemBase {
  tabId: string;
  label: string;
  href?: string;
  appOnly?: boolean;
}

export interface CommandSlotItem extends SlotItemBase {
  label: string;
  group: string;
  hint?: string;
  icon?: IconName;
  run: () => void;
}

export interface SlotHideEntry {
  pluginId: string;
  targetId: string;
}

export interface SlotReplaceEntry<T> {
  pluginId: string;
  targetId: string;
  item: T;
}

export interface SlotItemMap {
  'sidebar.nav': SidebarNavItem;
  'page.view': PageViewItem;
  'session.header.actions': ActionSlotItem;
  'session.rightPanel': RightPanelItem;
  'session.composer.actions': ActionSlotItem;
  'session.composer.context': SlotItemBase;
  'project.tabs': TabSlotItem;
  'settings.tabs': TabSlotItem;
  'commandPalette.commands': CommandSlotItem;
}
