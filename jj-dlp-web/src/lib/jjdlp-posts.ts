import type { PostItem, PostSection } from './jjdlp-types';

export interface AccountRef {
  siteId: number;
  name: string;
}

/** True when the post belongs to the given library section. */
export function inSection(post: PostItem, section: PostSection): boolean {
  if ((post.state === 'Removed') !== (section === 'dismissed')) return false;
  switch (section) {
    case 'dismissed':
      return true;
    case 'unviewed':
      return !post.viewed;
    case 'viewed':
      return post.viewed;
    case 'starred':
      return post.starred;
    case 'failed':
      return post.state === 'Failed';
  }
}

/** True when the post belongs to the account (or any account when null). */
export function matchesAccount(post: PostItem, account: AccountRef | null): boolean {
  return (
    !account ||
    (post.site_id === account.siteId && post.account.toLowerCase() === account.name.toLowerCase())
  );
}

/** Counts posts in a section, optionally limited to one account. */
export function countSection(posts: PostItem[], section: PostSection, account: AccountRef | null): number {
  let n = 0;
  for (const p of posts) if (inSection(p, section) && matchesAccount(p, account)) n++;
  return n;
}

/** True when the post has a saved file the viewer can play. */
export function canStream(post: PostItem): boolean {
  return post.state === 'Ready' && post.has_media;
}

/** Formats the time since `unixSecs` as `just now`, `5m ago`, `3h ago` or `2d ago`. */
export function formatAgo(unixSecs: number, now: number): string {
  const diff = Math.max(0, now - unixSecs);
  if (diff < 60) return 'just now';
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}
