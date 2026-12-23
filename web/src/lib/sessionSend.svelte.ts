import { api } from '$lib/api';
import type { PromptFile, PromptImage } from '$lib/api/types';
import { splitAttachments, toPromptFile, toPromptImage } from '$lib/images';
import { sessionPath } from '$lib/route';
import { sessionRuntime } from '$lib/sessionRuntime.svelte';
import { draftStorageKey, isSteering, withOptimistic, withoutOptimistic } from '$lib/sessionSend';

let sendChain: Promise<void> = Promise.resolve();
let optSeq = 0;

export type PendingDraftPrompt = {
  sessionId: string;
  text: string;
  images: PromptImage[];
  documents: PromptFile[];
  voice?: boolean;
};

const pendingDraftPrompts = new Map<string, PendingDraftPrompt>();

export function takePendingDraftPrompt(sessionId: string) {
  const pending = pendingDraftPrompts.get(sessionId);
  if (!pending) return null;
  pendingDraftPrompts.delete(sessionId);
  return pending;
}

const encode = async (files: File[]) => {
  const split = splitAttachments(files);
  return {
    images: await Promise.all(split.images.map(toPromptImage)),
    documents: await Promise.all(split.files.map(toPromptFile))
  };
};

export async function sendDraft(input: {
  projectId: string | undefined;
  model: string;
  text: string;
  files: File[];
  thoughtLevel: string;
  go: (path: string) => Promise<unknown>;
  voice?: boolean;
}) {
  const { projectId, model, text, files, thoughtLevel, go } = input;
  const voice = input.voice === true;
  if (!projectId) throw new Error('Choose a Project first.');
  if (!model) throw new Error('Choose a model first.');
  const { images, documents } = await encode(files);
  const created = await api.createSession(projectId, undefined, model, thoughtLevel || undefined);
  sessionRuntime.sessions = [created, ...sessionRuntime.sessions];
  sessionRuntime.statuses = { ...sessionRuntime.statuses, [created.id]: 'working' };
  pendingDraftPrompts.set(created.id, { sessionId: created.id, text, images, documents, ...(voice ? { voice: true } : {}) });
  try {
    localStorage.removeItem(draftStorageKey(projectId));
    localStorage.removeItem(`wick-loop:draft-voice:draft:${projectId}`);
  } catch {}
  await go(sessionPath(projectId, created.id));
}

export async function sendPrompt(text: string, files: File[], options?: { async?: boolean; voice?: boolean; prepared?: { images: PromptImage[]; documents: PromptFile[] } }) {
  const target = sessionRuntime.selected;
  if (!target) throw new Error('Select a Session first.');
  const voice = options?.voice === true;
  const working = sessionRuntime.feed.status === 'working';
  const steer = isSteering(working, sessionRuntime.inFlightSends);
  const optId = `opt-${++optSeq}`;
  const split = splitAttachments(files);
  sessionRuntime.feed = withOptimistic(sessionRuntime.feed, optId, text, split.images.length || undefined, steer, voice);
  if (!steer) sessionRuntime.statuses = { ...sessionRuntime.statuses, [target]: 'working' };
  sessionRuntime.inFlightSends += 1;
  const job = sendChain
    .catch(() => {})
    .then(async () => {
      const { images, documents } = options?.prepared ?? await encode(files);
      if (steer) {
        if (voice) await api.steer(target, text, images, documents, true);
        else await api.steer(target, text, images, documents);
      }
      else if (options?.async) await api.prompt(target, text, images, documents, voice ? { async: true, voice: true } : { async: true });
      else if (voice) await api.prompt(target, text, images, documents, { voice: true });
      else await api.prompt(target, text, images, documents);
    });
  sendChain = job;
  try {
    await job;
  } catch (cause) {
    if (sessionRuntime.selected === target) {
      const hadOtherWork = sessionRuntime.feed.status === 'working' && sessionRuntime.inFlightSends > 1;
      const rollback = !steer && !hadOtherWork;
      sessionRuntime.feed = withoutOptimistic(sessionRuntime.feed, optId, rollback ? 'idle' : sessionRuntime.feed.status);
      if (rollback) sessionRuntime.statuses = { ...sessionRuntime.statuses, [target]: 'idle' };
    }
    throw cause;
  } finally {
    sessionRuntime.inFlightSends = Math.max(0, sessionRuntime.inFlightSends - 1);
  }
}

export async function cancel() {
  const target = sessionRuntime.selected;
  if (!target) return;
  const prevStatus = sessionRuntime.statuses[target];
  const prevFeedStatus = sessionRuntime.feed.status;
  sessionRuntime.feed = { ...sessionRuntime.feed, status: 'idle' };
  sessionRuntime.statuses = { ...sessionRuntime.statuses, [target]: 'idle' };
  try {
    await api.cancel(target);
  } catch (cause) {
    if (sessionRuntime.selected === target && sessionRuntime.feed.status === 'idle') {
      sessionRuntime.feed = { ...sessionRuntime.feed, status: prevFeedStatus };
    }
    if (sessionRuntime.statuses[target] === 'idle' && prevStatus) {
      sessionRuntime.statuses = { ...sessionRuntime.statuses, [target]: prevStatus };
    }
    sessionRuntime.fail(cause);
  }
}
