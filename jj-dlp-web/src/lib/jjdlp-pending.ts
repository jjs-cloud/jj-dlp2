import type { PostItem, PostsStatusPayload } from './jjdlp-types';

/** Ids of dismissed or deleted posts that are hidden before the host's status reports them gone. */
export type Pending = ReadonlySet<string>;

/** True once the host's status shows the post as dismissed. */
const confirmed = (post: PostItem | undefined): boolean => !post || post.state === 'Removed';

/** The ids the host has not reported yet; `pending` itself when none were. */
export function unconfirmed(pending: Pending, status: PostsStatusPayload): Pending {
  if (pending.size === 0) return pending;
  const posts = new Map(status.posts.map((p) => [p.id, p]));
  const left = new Set([...pending].filter((id) => !confirmed(posts.get(id))));
  return left.size === pending.size ? pending : left;
}

/** The status as it will be once the pending posts are gone. */
export function applyPending(status: PostsStatusPayload, pending: Pending): PostsStatusPayload {
  if (pending.size === 0) return status;
  return { ...status, posts: status.posts.filter((p) => !pending.has(p.id) || confirmed(p)) };
}
