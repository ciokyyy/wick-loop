import { pluginStore } from './store.svelte';
import type {
  SlotHideEntry,
  SlotItemBase,
  SlotItemMap,
  SlotName,
  SlotReplaceEntry
} from './types';

type Registration = { seq: number; item: SlotItemBase };
type HideRegistration = SlotHideEntry & { seq: number };
type ReplaceRegistration = SlotReplaceEntry<SlotItemBase> & { seq: number };

const slotState = $state({ version: 0 });
const adds: Partial<Record<SlotName, Registration[]>> = {};
const hides: Partial<Record<SlotName, HideRegistration[]>> = {};
const replaces: Partial<Record<SlotName, ReplaceRegistration[]>> = {};
let seq = 0;

function bump() {
  slotState.version += 1;
}

function isBuiltinPlugin(pluginId: string): boolean {
  const known = pluginStore.plugins.find((plugin) => plugin.id === pluginId);
  if (known) return known.kind === 'builtin';
  return pluginId === 'core' || pluginId.startsWith('plugin.') || pluginId.startsWith('harness.');
}

function enabled(pluginId: string): boolean {
  return pluginId === 'core' || pluginStore.isEnabled(pluginId);
}

function list<T>(map: Partial<Record<SlotName, T[]>>, slot: SlotName): T[] {
  const current = map[slot];
  if (current) return current;
  const created: T[] = [];
  map[slot] = created;
  return created;
}

function removeEntry<T>(map: Partial<Record<SlotName, T[]>>, slot: SlotName, entry: T) {
  const entries = list(map, slot);
  const index = entries.indexOf(entry);
  if (index < 0) return;
  entries.splice(index, 1);
  bump();
}

export function registerSlotItem<K extends SlotName>(slot: K, item: SlotItemMap[K]): () => void {
  const entry: Registration = { seq: ++seq, item: item as SlotItemBase };
  list(adds, slot).push(entry);
  bump();
  return () => removeEntry(adds, slot, entry);
}

export function hideSlotItem(slot: SlotName, pluginId: string, targetId: string): () => void {
  const entry: HideRegistration = { pluginId, targetId, seq: ++seq };
  list(hides, slot).push(entry);
  bump();
  return () => removeEntry(hides, slot, entry);
}

export function replaceSlotItem<K extends SlotName>(
  slot: K,
  pluginId: string,
  targetId: string,
  item: SlotItemMap[K]
): () => void {
  if (!isBuiltinPlugin(pluginId)) {
    console.warn(`replaceSlotItem is restricted to built-in plugins: ${pluginId}`);
    return () => {};
  }
  const entry: ReplaceRegistration = { pluginId, targetId, item: item as SlotItemBase, seq: ++seq };
  list(replaces, slot).push(entry);
  bump();
  return () => removeEntry(replaces, slot, entry);
}

function entryPluginId(entry: { pluginId?: string; item?: { pluginId: string } }): string | undefined {
  return entry.item?.pluginId ?? entry.pluginId;
}

export function clearPluginSlots(pluginId: string) {
  let changed = false;
  for (const map of [adds, hides, replaces] as Partial<Record<SlotName, { pluginId?: string; item?: { pluginId: string } }[]>>[]) {
    for (const slot of Object.keys(map) as SlotName[]) {
      const entries = map[slot];
      if (!entries) continue;
      const kept = entries.filter((entry) => entryPluginId(entry) !== pluginId);
      if (kept.length !== entries.length) {
        map[slot] = kept;
        changed = true;
      }
    }
  }
  if (changed) bump();
}

function activeReplaces(slot: SlotName): Map<string, ReplaceRegistration> {
  const chosen = new Map<string, ReplaceRegistration>();
  const entries = [...list(replaces, slot)].sort((a, b) => a.seq - b.seq);
  for (const entry of entries) {
    if (!enabled(entry.pluginId)) continue;
    if (chosen.has(entry.targetId)) {
      console.warn(`replaceSlotItem conflict for ${slot}:${entry.targetId}; last registered wins`);
    }
    chosen.set(entry.targetId, entry);
  }
  return chosen;
}

function activeHides(slot: SlotName): Set<string> {
  const targets = new Set<string>();
  for (const entry of list(hides, slot)) {
    if (enabled(entry.pluginId)) targets.add(entry.targetId);
  }
  return targets;
}

export function resolveSlot<K extends SlotName>(slot: K): SlotItemMap[K][] {
  void slotState.version;
  const replacement = activeReplaces(slot);
  const hidden = activeHides(slot);
  const result: { item: SlotItemBase; seq: number }[] = [];
  for (const entry of list(adds, slot)) {
    const base = entry.item;
    if (!enabled(base.pluginId)) continue;
    if (base.when?.() === false) continue;
    if (hidden.has(base.id)) continue;
    const swapped = replacement.get(base.id)?.item ?? base;
    if (swapped.when?.() === false) continue;
    result.push({ item: swapped, seq: entry.seq });
  }
  return result
    .sort((a, b) => a.item.order - b.item.order || a.seq - b.seq)
    .map((entry) => entry.item) as SlotItemMap[K][];
}
