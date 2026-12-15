import type { Component } from 'svelte';
import {
  Activity,
  ChartColumn,
  Code,
  Eye,
  FileText,
  Folder,
  Key,
  Layers,
  LayoutTemplate,
  PanelRight,
  Plug,
  Settings,
  Sparkles,
  Terminal,
  Wrench
} from '@lucide/svelte';
import type { View } from '$lib/route';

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

export type IconName =
  | 'chart-column'
  | 'key'
  | 'activity'
  | 'folder'
  | 'settings'
  | 'plug'
  | 'panel-right'
  | 'layers'
  | 'sparkles'
  | 'code'
  | 'layout'
  | 'terminal'
  | 'file-text'
  | 'eye'
  | 'wrench';

const ICONS: Record<IconName, Component> = {
  'chart-column': ChartColumn,
  key: Key,
  activity: Activity,
  folder: Folder,
  settings: Settings,
  plug: Plug,
  'panel-right': PanelRight,
  layers: Layers,
  sparkles: Sparkles,
  code: Code,
  layout: LayoutTemplate,
  terminal: Terminal,
  'file-text': FileText,
  eye: Eye,
  wrench: Wrench
};

export function resolveIcon(name?: string): Component {
  return ICONS[name as IconName] ?? Plug;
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

export interface PageViewItem extends SlotItemBase {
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
  defaultWidth?: number;
  component?: Component<any>;
  externalPluginId?: string;
  entry?: string;
  css?: string;
}

export interface TabSlotItem extends SlotItemBase {
  tabId: string;
  label: string;
  href?: string;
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
