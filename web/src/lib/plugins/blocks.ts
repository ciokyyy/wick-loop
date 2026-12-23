import { mount, unmount, type Component } from 'svelte';
import BlockComposer from '$lib/components/BlockComposer.svelte';
import BlockFeed from '$lib/components/BlockFeed.svelte';
import BlockNewSessionButton from '$lib/components/BlockNewSessionButton.svelte';
import BlockSessionList from '$lib/components/BlockSessionList.svelte';
import BlockSessionView from '$lib/components/BlockSessionView.svelte';
import { appsStore } from '$lib/apps/store.svelte';
import { appSessionPath } from '$lib/apps/paths';
import { sessionRuntime } from '$lib/plugins/blockRuntime';
import type { BlockKind, HostApiBlocks } from './hostApi';

interface BlocksContext {
  pluginId: string;
  appProjectId?: string | null;
  cleanups: Set<() => void>;
  navigate?: (path: string) => void | Promise<void>;
}

type BlockComponent = Component<any>;

const BLOCKS: Record<BlockKind, BlockComponent> = {
  sessionList: BlockSessionList,
  sessionView: BlockSessionView,
  feed: BlockFeed,
  composer: BlockComposer,
  newSessionButton: BlockNewSessionButton
};

function isForeignSession(projectId: string, sessionId: string): boolean {
  if (sessionRuntime.sessions.some((session) => session.id === sessionId && session.projectId !== projectId)) return true;
  if (sessionRuntime.selectedSession?.id === sessionId && sessionRuntime.selectedSession.projectId !== projectId) return true;
  for (const [owner, sessions] of Object.entries(appsStore.sessions)) {
    if (owner !== projectId && sessions.some((session) => session.id === sessionId)) return true;
  }
  return false;
}

function blockComponent(target: Element, kind: BlockKind): BlockComponent {
  if (!(target instanceof Element)) throw new Error('Block target must be an Element');
  const component = BLOCKS[kind];
  if (!component) throw new Error(`Unknown block kind: ${String(kind)}`);
  return component;
}

function assertBlockProps(projectId: string, props: Record<string, unknown>): void {
  if (!props || typeof props !== 'object' || Array.isArray(props)) throw new Error('Block props must be an object');
  if (props.projectId != null && props.projectId !== projectId) throw new Error('Block projectId does not belong to this App');
}

function assertOwnSession(projectId: string, sessionId: unknown): void {
  if (typeof sessionId === 'string' && sessionId && isForeignSession(projectId, sessionId)) {
    throw new Error('Block sessionId does not belong to this App');
  }
}

export function createHostApiBlocks(ctx: BlocksContext): HostApiBlocks {
  return {
    mount(target: Element, kind: BlockKind, props: Record<string, unknown> = {}) {
      const projectId = ctx.appProjectId;
      if (!projectId) throw new Error('hostApi.blocks.mount is only available to App plugins');
      const component = blockComponent(target, kind);
      assertBlockProps(projectId, props);
      assertOwnSession(projectId, props.sessionId);
      const navigate =
        ctx.navigate ??
        ((path: string) => {
          if (typeof window !== 'undefined') window.location.assign(path);
        });
      const onselect =
        typeof props.onselect === 'function'
          ? (props.onselect as (id: string) => void)
          : (id: string) => {
              void navigate(appSessionPath(ctx.pluginId, id));
            };
      const mounted = mount(component, {
        target,
        props: {
          ...props,
          projectId,
          pluginId: ctx.pluginId,
          onselect,
          onNavigate: navigate
        }
      });
      let stopped = false;
      const stop = () => {
        if (stopped) return;
        stopped = true;
        ctx.cleanups.delete(stop);
        void unmount(mounted);
      };
      ctx.cleanups.add(stop);
      return stop;
    }
  };
}
