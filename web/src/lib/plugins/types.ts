import type { Component } from 'svelte';
import Activity from '@lucide/svelte/icons/activity';
import Braces from '@lucide/svelte/icons/braces';
import ChartColumn from '@lucide/svelte/icons/chart-column';
import Code from '@lucide/svelte/icons/code';
import Eye from '@lucide/svelte/icons/eye';
import FileText from '@lucide/svelte/icons/file-text';
import Folder from '@lucide/svelte/icons/folder';
import FolderClosed from '@lucide/svelte/icons/folder-closed';
import Gauge from '@lucide/svelte/icons/gauge';
import Key from '@lucide/svelte/icons/key';
import Layers from '@lucide/svelte/icons/layers';
import LayoutTemplate from '@lucide/svelte/icons/layout-template';
import Link from '@lucide/svelte/icons/link';
import PanelLeft from '@lucide/svelte/icons/panel-left';
import PanelRight from '@lucide/svelte/icons/panel-right';
import Plug from '@lucide/svelte/icons/plug';
import Plus from '@lucide/svelte/icons/plus';
import RotateCw from '@lucide/svelte/icons/rotate-cw';
import ScrollText from '@lucide/svelte/icons/scroll-text';
import Settings from '@lucide/svelte/icons/settings';
import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
import Sparkles from '@lucide/svelte/icons/sparkles';
import Terminal from '@lucide/svelte/icons/terminal';
import Wrench from '@lucide/svelte/icons/wrench';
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
  | 'activity'
  | 'braces'
  | 'chart-column'
  | 'code'
  | 'eye'
  | 'file-text'
  | 'folder'
  | 'folder-closed'
  | 'gauge'
  | 'key'
  | 'layers'
  | 'layout'
  | 'link'
  | 'panel-left'
  | 'panel-right'
  | 'plug'
  | 'plus'
  | 'rotate-cw'
  | 'scroll-text'
  | 'settings'
  | 'sliders-horizontal'
  | 'sparkles'
  | 'terminal'
  | 'wrench';

const ICONS: Record<IconName, Component> = {
  activity: Activity,
  braces: Braces,
  'chart-column': ChartColumn,
  code: Code,
  eye: Eye,
  'file-text': FileText,
  folder: Folder,
  'folder-closed': FolderClosed,
  gauge: Gauge,
  key: Key,
  layers: Layers,
  layout: LayoutTemplate,
  link: Link,
  'panel-left': PanelLeft,
  'panel-right': PanelRight,
  plug: Plug,
  plus: Plus,
  'rotate-cw': RotateCw,
  'scroll-text': ScrollText,
  settings: Settings,
  'sliders-horizontal': SlidersHorizontal,
  sparkles: Sparkles,
  terminal: Terminal,
  wrench: Wrench
};

export function resolveIcon(name?: string): Component {
  return ICONS[name as IconName] ?? Plug;
}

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
