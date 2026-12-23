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
import LayoutGrid from '@lucide/svelte/icons/layout-grid';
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
  | 'layout-grid'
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
  'layout-grid': LayoutGrid,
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
