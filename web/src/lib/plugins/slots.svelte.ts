import { untrack } from 'svelte';
import { pluginStore } from './store.svelte';
import type { ComposerContextChip, ComposerContextInput } from './hostApi';
import type {
  SlotHideEntry,
  SlotItemBase,
  SlotItemMap,
  SlotName,
  SlotReplaceEntry
} from './types';

export { formatPluginContextPrefix } from './hostApi';
export type { ComposerContextChip } from './hostApi';
type Registration = { seq: number; item: SlotItemBase };
type HideRegistration = SlotHideEntry & { seq: number };
type ReplaceRegistration = SlotReplaceEntry<SlotItemBase> & { seq: number };

const slotState = $state({ version: 0 });
const adds: Partial<Record<SlotName, Registration[]>> = {};
const hides: Partial<Record<SlotName, HideRegistration[]>> = {};
const replaces: Partial<Record<SlotName, ReplaceRegistration[]>> = {};
let seq = 0;

function bump() {
  slotState.version = untrack(() => slotState.version) + 1;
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

const MAX_CONTEXT_CHIPS = 5;
const MAX_CONTEXT_BYTES = 8 * 1024;
const TRUNCATION_MARKER = '\n[truncated]';
const encoder = new TextEncoder();
const decoder = new TextDecoder();
let composerContext = $state<ComposerContextChip[]>([]);

function byteLength(value: string): number {
  return encoder.encode(value).length;
}

function clampContent(content: string, maxBytes: number): { content: string; truncated: boolean } {
  if (byteLength(content) <= maxBytes) return { content, truncated: false };
  const budget = Math.max(0, maxBytes - byteLength(TRUNCATION_MARKER));
  let cut = decoder.decode(encoder.encode(content).slice(0, budget));
  while (cut && byteLength(cut + TRUNCATION_MARKER) > maxBytes) {
    const chars = Array.from(cut);
    chars.pop();
    cut = chars.join('');
  }
  return { content: cut + TRUNCATION_MARKER, truncated: true };
}

export function addComposerContext(pluginId: string, chip: ComposerContextInput) {
  const id = String(chip.id);
  const kept = composerContext.filter((entry) => !(entry.pluginId === pluginId && entry.id === id));
  const clamped = clampContent(String(chip.content ?? ''), MAX_CONTEXT_BYTES);
  const next: ComposerContextChip = clamped.truncated
    ? { pluginId, id, label: String(chip.label ?? id), content: clamped.content, truncated: true }
    : { pluginId, id, label: String(chip.label ?? id), content: clamped.content };
  let total = kept.reduce((sum, entry) => sum + byteLength(entry.content), 0) + byteLength(next.content);
  while (kept.length > 0 && total > MAX_CONTEXT_BYTES) {
    const dropped = kept.shift();
    if (dropped) total -= byteLength(dropped.content);
  }
  kept.push(next);
  while (kept.length > MAX_CONTEXT_CHIPS) kept.shift();
  composerContext = kept;
}

export function composerContextChips(): ComposerContextChip[] {
  return composerContext.map((chip) => ({ ...chip }));
}

export function removeComposerContext(pluginId: string, id: string) {
  const next = composerContext.filter((entry) => !(entry.pluginId === pluginId && entry.id === id));
  if (next.length !== composerContext.length) composerContext = next;
}

export function clearComposerContext() {
  composerContext = [];
}

export function restoreComposerContext(snapshot: ComposerContextChip[]) {
  composerContext = snapshot.map((chip) => ({ ...chip }));
}

export function clearPluginComposerContext(pluginId: string) {
  const next = composerContext.filter((entry) => entry.pluginId !== pluginId);
  if (next.length !== composerContext.length) composerContext = next;
}
