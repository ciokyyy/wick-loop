import type { FeedItem, FeedState } from './feed';
import type { SessionStatus } from './api/types';

export const isSteering = (working: boolean, inFlightSends: number) => working || inFlightSends > 0;

export const draftStorageKey = (projectId: string) => `wick-loop:draft:draft:${projectId}`;

export function withOptimistic(
  feed: FeedState,
  id: string,
  text: string,
  imagesCount: number | undefined,
  steer: boolean,
  voice = false
): FeedState {
  const item: FeedItem = steer
    ? { id, kind: 'steer', text, imagesCount, route: 'pending', optimistic: true, ...(voice ? { voice: true } : {}) }
    : { id, kind: 'user', text, imagesCount, optimistic: true, ...(voice ? { voice: true } : {}) };
  return { ...feed, status: steer ? feed.status : 'working', items: [...feed.items, item] };
}

export const withoutOptimistic = (feed: FeedState, id: string, status: SessionStatus): FeedState => ({
  ...feed,
  items: feed.items.filter((item) => item.id !== id),
  status
});
