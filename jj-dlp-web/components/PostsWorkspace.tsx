'use client';

import { useEffect, useMemo, useRef, useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import {
  AlertTriangle,
  ArrowDownUp,
  CheckCheck,
  Download,
  ExternalLink,
  Eye,
  EyeOff,
  FolderOpen,
  Image as ImageIcon,
  RotateCcw,
  Search,
  Sparkles,
  Star,
  Trash2,
  X,
} from 'lucide-react';
import {
  PostItem,
  PostSection,
  PostsActionPayload,
  PostsStatusPayload,
} from '@/lib/jjdlp-types';
import { safeHttpUrl } from '@/lib/jjdlp-url';
import { AccountsPanel } from './AccountsPanel';
import { PostFeedViewer } from './PostFeedViewer';
import { PostThumbPreview } from './PostThumbPreview';

interface PostsWorkspaceProps {
  status: PostsStatusPayload;
  newestFirst: boolean;
  onToggleSort: () => void;
  selectedAccount: { siteId: number; name: string } | null;
  onSelectAccount: (acc: { siteId: number; name: string } | null) => void;
  onAction: (payload: PostsActionPayload) => Promise<void>;
  onOpenAccountsTab: () => void;
  busyKey: string | null;
}

function formatDuration(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = secs % 60;
  if (h > 0) return `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  return `${m}:${String(s).padStart(2, '0')}`;
}

function formatAgo(unixSecs: number): string {
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSecs);
  if (diff < 60) return 'just now';
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}

function inSection(post: PostItem, section: PostSection): boolean {
  if (post.state === 'Removed') return false;
  switch (section) {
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

export function PostsWorkspace({
  status,
  newestFirst,
  onToggleSort,
  selectedAccount,
  onSelectAccount,
  onAction,
  onOpenAccountsTab,
  busyKey,
}: PostsWorkspaceProps) {
  const [section, setSection] = useState<PostSection>('unviewed');
  const [search, setSearch] = useState('');
  const [limit, setLimit] = useState(40);
  const [viewerPostId, setViewerPostId] = useState<string | null>(null);
  const [feedIds, setFeedIds] = useState<string[]>([]);
  const [feedOpen, setFeedOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<PostItem | null>(null);

  const accountErrors = useMemo(() => {
    const errs: Array<{ siteName: string; account: string; message: string }> = [];
    for (const s of status.sites) {
      for (const a of s.accounts) {
        if (a.error) errs.push({ siteName: s.name, account: a.name, message: a.error });
      }
    }
    return errs;
  }, [status.sites]);

  const counts = useMemo(() => {
    const matchesAcct = (p: PostItem) =>
      !selectedAccount ||
      (p.site_id === selectedAccount.siteId &&
        p.account.toLowerCase() === selectedAccount.name.toLowerCase());
    let unviewed = 0;
    let viewed = 0;
    let starred = 0;
    let failed = 0;
    for (const p of status.posts) {
      if (p.state === 'Removed' || !matchesAcct(p)) continue;
      if (!p.viewed) unviewed++;
      if (p.viewed) viewed++;
      if (p.starred) starred++;
      if (p.state === 'Failed') failed++;
    }
    return { unviewed, viewed, starred, failed };
  }, [status.posts, selectedAccount]);

  const visiblePosts = useMemo(() => {
    const q = search.trim().toLowerCase();
    const list = status.posts.filter((p) => {
      if (!inSection(p, section)) return false;
      if (
        selectedAccount &&
        (p.site_id !== selectedAccount.siteId ||
          p.account.toLowerCase() !== selectedAccount.name.toLowerCase())
      ) {
        return false;
      }
      if (q && !p.title.toLowerCase().includes(q) && !p.account.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });
    list.sort((a, b) => {
      const ta = a.posted_at ?? a.found_at;
      const tb = b.posted_at ?? b.found_at;
      return newestFirst ? tb - ta : ta - tb;
    });
    return list;
  }, [status.posts, section, selectedAccount, search, newestFirst]);

  const shownPosts = visiblePosts.slice(0, limit);

  const sections: Array<{ key: PostSection; label: string; count: number }> = [
    { key: 'unviewed', label: 'Unviewed', count: counts.unviewed },
    { key: 'viewed', label: 'Viewed', count: counts.viewed },
    { key: 'starred', label: 'Starred', count: counts.starred },
    ...(counts.failed > 0 || section === 'failed'
      ? [{ key: 'failed' as const, label: 'Failed', count: counts.failed }]
      : []),
  ];

  const handleOpenPost = (post: PostItem) => {
    setFeedIds(visiblePosts.map((p) => p.id));
    setViewerPostId(post.id);
    setFeedOpen(true);
  };

  const handleFeedActive = (post: PostItem) => {
    setViewerPostId(post.id);
    if (!post.viewed && post.opened_at === null) {
      void onAction({ action: 'set_opened', ids: [post.id] });
    }
  };

  const openedIdsRef = useRef<string[]>([]);
  openedIdsRef.current = status.posts.filter((p) => p.opened_at !== null && !p.viewed).map((p) => p.id);
  const onActionRef = useRef(onAction);
  onActionRef.current = onAction;

  // Marks opened posts viewed when leaving the Posts tab.
  useEffect(
    () => () => {
      const ids = openedIdsRef.current;
      if (ids.length > 0) void onActionRef.current({ action: 'set_viewed', ids, viewed: true });
    },
    []
  );

  // Marks opened posts viewed when switching sections.
  const handleSetSection = (next: PostSection) => {
    if (next !== section && openedIdsRef.current.length > 0) {
      void onAction({ action: 'set_viewed', ids: openedIdsRef.current, viewed: true });
    }
    setSection(next);
    setLimit(40);
  };

  const closeViewer = () => {
    setFeedOpen(false);
    setViewerPostId(null);
  };

  return (
    <div className="flex flex-col gap-5 lg:flex-row lg:items-start">
      {/* Desktop Accounts Sidebar */}
      <aside className="hidden w-72 shrink-0 lg:block">
        <AccountsPanel
          status={status}
          selectedAccount={selectedAccount}
          onSelectAccount={(acc) => {
            onSelectAccount(acc);
            setLimit(40);
          }}
          onAction={onAction}
          busyKey={busyKey}
          compact
        />
      </aside>

      {/* Main Posts Viewport */}
      <div className="min-w-0 flex-1 space-y-4">
        {/* Library Sections + Toolbar */}
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex w-full items-center gap-1 overflow-x-auto rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-1 sm:w-auto">
              {sections.map((item) => {
                const active = section === item.key;
                return (
                  <button
                    key={item.key}
                    type="button"
                    onClick={() => handleSetSection(item.key)}
                    className={`flex min-h-[40px] flex-1 items-center justify-center gap-1.5 rounded-lg px-3 text-xs font-medium transition-colors whitespace-nowrap sm:flex-initial ${
                      active
                        ? 'bg-[var(--jj-accent)] text-[#060913]'
                        : 'text-[var(--jj-muted)] hover:text-[var(--jj-text)]'
                    }`}
                  >
                    <span>{item.label}</span>
                    <span className={`font-mono tabular-nums ${active ? 'text-[#060913]/80' : 'text-[var(--jj-muted)]'}`}>
                      {item.count}
                    </span>
                  </button>
                );
              })}
            </div>

            {selectedAccount && (
              <button
                type="button"
                onClick={() => onSelectAccount(null)}
                className="flex min-h-[40px] items-center gap-2 rounded-lg border border-[var(--jj-accent)]/60 bg-[var(--jj-accent)]/10 px-3 text-xs font-medium text-[var(--jj-text)]"
              >
                <span>Filtered: @{selectedAccount.name}</span>
                <X className="h-3.5 w-3.5" />
              </button>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="relative min-w-[200px] flex-1">
              <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--jj-muted)]" />
              <input
                type="text"
                value={search}
                onChange={(e) => {
                  setSearch(e.target.value);
                  setLimit(40);
                }}
                placeholder="Search title or account…"
                className="min-h-[44px] w-full rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] pl-9 pr-9 text-base text-[var(--jj-text)] placeholder:text-[var(--jj-muted)]/60 focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
              />
              {search && (
                <button
                  type="button"
                  onClick={() => setSearch('')}
                  aria-label="Clear search"
                  className="absolute right-1 top-1/2 flex h-9 w-9 -translate-y-1/2 items-center justify-center rounded-md text-[var(--jj-muted)] hover:text-[var(--jj-text)]"
                >
                  <X className="h-4 w-4" />
                </button>
              )}
            </div>

            <button
              type="button"
              onClick={onToggleSort}
              className="flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3.5 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
            >
              <ArrowDownUp className="h-4 w-4 text-[var(--jj-accent2)]" />
              {newestFirst ? 'Newest' : 'Oldest'}
            </button>

            {section === 'unviewed' && visiblePosts.length > 0 && (
              <button
                type="button"
                onClick={() =>
                  onAction({
                    action: 'set_viewed',
                    ids: visiblePosts.map((p) => p.id),
                    viewed: true,
                  })
                }
                className="flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3.5 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
              >
                <CheckCheck className="h-4 w-4 text-[var(--jj-live)]" />
                Mark all viewed
              </button>
            )}
          </div>
        </div>

        {/* Account Check Errors */}
        {accountErrors.length > 0 && (
          <div className="space-y-1.5 rounded-xl border border-[var(--jj-warn)]/40 bg-[var(--jj-warn)]/10 p-3 text-xs text-[var(--jj-warn)]">
            {accountErrors.map((err) => (
              <div key={`${err.siteName}-${err.account}`} className="flex items-start gap-2">
                <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                <span>
                  <strong className="font-semibold">@{err.account}</strong> ({err.siteName}): {err.message}
                </span>
              </div>
            ))}
          </div>
        )}

        {/* Empty State or Posts Grid */}
        {visiblePosts.length === 0 ? (
          <div className="flex flex-col items-center justify-center rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] px-6 py-14 text-center">
            <p className="text-base font-semibold text-[var(--jj-text)]">
              {status.sites.every((s) => s.accounts.length === 0)
                ? 'No accounts added yet'
                : section === 'unviewed'
                  ? "You're all caught up"
                  : section === 'viewed'
                    ? 'No viewed posts yet'
                    : section === 'starred'
                      ? 'No starred posts yet'
                      : 'No failed downloads'}
            </p>
            <p className="mt-1.5 max-w-md text-sm text-[var(--jj-muted)]">
              {status.sites.every((s) => s.accounts.length === 0)
                ? 'Add a TikTok, YouTube Shorts, Twitter/X, Instagram, or Snapchat account to start monitoring new posts.'
                : 'Try switching sections, clearing filters, or checking accounts now.'}
            </p>
            {status.sites.every((s) => s.accounts.length === 0) && (
              <button
                type="button"
                onClick={onOpenAccountsTab}
                className="mt-4 min-h-[44px] rounded-lg bg-[var(--jj-accent)] px-5 text-sm font-semibold text-[#060913] lg:hidden"
              >
                Add an Account
              </button>
            )}
          </div>
        ) : (
          <>
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-3">
              {shownPosts.map((post) => {
                const seen = post.viewed || post.opened_at !== null;
                const isTiktokVideo = !post.photo && post.url.toLowerCase().includes('tiktok.com');
                const hqLit = post.hq || post.hq_want;
                const canRequestHq =
                  isTiktokVideo &&
                  !hqLit &&
                  (post.state === 'Remote' ||
                    post.state === 'Failed' ||
                    post.state === 'Ready' ||
                    post.state === 'Queued');

                const stateLabel =
                  post.state === 'Downloading'
                    ? 'Downloading…'
                    : post.state === 'Queued'
                      ? 'Queued'
                      : post.state === 'Failed'
                        ? 'Failed'
                        : post.state === 'Remote'
                          ? 'Not saved'
                          : null;

                return (
                  <article
                    key={post.id}
                    className="flex flex-col overflow-hidden rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-2.5 transition-colors hover:border-[var(--jj-accent)]/50"
                  >
                    {/* Thumbnail trigger */}
                    <div className="relative aspect-[3/4] w-full overflow-hidden rounded-xl bg-black">
                      <button
                        type="button"
                        onClick={() => handleOpenPost(post)}
                        disabled={post.state === 'Downloading'}
                        className="block h-full w-full text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--jj-accent)]"
                      >
                        <PostThumbPreview post={post} dimmed={seen} />
                      </button>

                      {/* Media state overlays */}
                      {stateLabel && (
                        <span
                          className={`pointer-events-none absolute left-2 top-2 rounded-md bg-black/75 px-2 py-0.5 text-[11px] font-medium ${
                            post.state === 'Failed'
                              ? 'text-[var(--jj-danger)]'
                              : post.state === 'Downloading'
                                ? 'text-[var(--jj-accent2)]'
                                : post.state === 'Remote'
                                  ? 'text-[var(--jj-warn)]'
                                  : 'text-white/90'
                          }`}
                        >
                          {stateLabel}
                        </span>
                      )}

                      {(post.state === 'Remote' || post.state === 'Failed') && (
                        <button
                          type="button"
                          onClick={() => onAction({ action: 'dismiss', id: post.id })}
                          aria-label={`Dismiss ${post.title || post.id}`}
                          className="absolute right-2 top-2 flex h-9 w-9 items-center justify-center rounded-lg bg-black/75 text-white/90 transition-colors hover:bg-[var(--jj-danger)]"
                        >
                          <X className="h-4 w-4" />
                        </button>
                      )}

                      {post.photo && (
                        <span className="pointer-events-none absolute bottom-2 left-2 flex items-center gap-1 rounded-md bg-black/75 px-2 py-0.5 text-[11px] text-white/90">
                          <ImageIcon className="h-3 w-3" />
                          Photo
                        </span>
                      )}

                      {post.duration !== null && (
                        <span className="pointer-events-none absolute bottom-2 right-2 rounded-md bg-black/75 px-2 py-0.5 font-mono text-[11px] text-white tabular-nums">
                          {formatDuration(post.duration)}
                        </span>
                      )}
                    </div>

                    {/* Unboxed Metadata Row */}
                    <div className="mt-2.5 flex items-center justify-between gap-2 px-1 text-xs text-[var(--jj-muted)]">
                      <div className="flex min-w-0 items-center gap-1.5">
                        <button
                          type="button"
                          onClick={() =>
                            onSelectAccount(
                              selectedAccount?.siteId === post.site_id &&
                                selectedAccount.name.toLowerCase() === post.account.toLowerCase()
                                ? null
                                : { siteId: post.site_id, name: post.account }
                            )
                          }
                          className="truncate font-medium text-[var(--jj-accent2)] hover:underline"
                        >
                          @{post.account}
                        </button>
                        <span aria-hidden="true">·</span>
                        <span className="truncate">{post.site_name}</span>
                        <span aria-hidden="true">·</span>
                        <span className="shrink-0 tabular-nums">
                          {formatAgo(post.posted_at ?? post.found_at)}
                        </span>
                      </div>

                      {isTiktokVideo && (
                        <button
                          type="button"
                          disabled={!canRequestHq}
                          onClick={() => onAction({ action: 'download_hq', id: post.id })}
                          title={hqLit ? 'TikTok HQ resolved or queued' : 'Resolve HQ via tikwm'}
                          className={`shrink-0 font-mono text-xs font-semibold ${
                            hqLit
                              ? 'text-[var(--jj-live)]'
                              : 'text-[var(--jj-muted)]/60 hover:text-[var(--jj-text)]'
                          }`}
                        >
                          HQ
                        </button>
                      )}
                    </div>

                    {/* Caption */}
                    <p className="mt-1.5 line-clamp-2 min-h-[2.5rem] px-1 text-sm leading-snug text-[var(--jj-text)]">
                      {post.title || '(no caption)'}
                    </p>

                    {post.state === 'Failed' && post.error && (
                      <p className="mt-1 line-clamp-2 px-1 text-xs text-[var(--jj-danger)]">
                        {post.error}
                      </p>
                    )}

                    {/* Action Grid (Touch-Friendly) */}
                    <div className="mt-3 space-y-1.5">
                      <div className="grid grid-cols-2 gap-1.5">
                        <button
                          type="button"
                          onClick={() => handleOpenPost(post)}
                          className="flex min-h-[42px] items-center justify-center gap-1.5 rounded-lg bg-[var(--jj-accent)] px-2 text-xs font-semibold text-[#060913] transition-opacity hover:opacity-90 whitespace-nowrap"
                        >
                          <Sparkles className="h-3.5 w-3.5" />
                          Open
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            onAction({ action: 'set_viewed', ids: [post.id], viewed: !seen })
                          }
                          className="flex min-h-[42px] items-center justify-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface-hi)] px-2 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
                        >
                          {seen ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
                          {seen ? 'Unview' : 'Viewed'}
                        </button>
                      </div>

                      <div className="grid grid-cols-3 gap-1.5">
                        <button
                          type="button"
                          onClick={() =>
                            onAction({ action: 'set_starred', id: post.id, starred: !post.starred })
                          }
                          aria-label={post.starred ? 'Unstar post' : 'Star post'}
                          className={`flex min-h-[42px] items-center justify-center gap-1 rounded-lg border px-2 text-xs font-medium transition-colors whitespace-nowrap ${
                            post.starred
                              ? 'border-[var(--jj-accent)] bg-[var(--jj-accent)]/15 text-[var(--jj-accent)]'
                              : 'border-[var(--jj-border)] bg-[var(--jj-bg)]/40 text-[var(--jj-muted)] hover:text-[var(--jj-text)]'
                          }`}
                        >
                          <Star className={`h-3.5 w-3.5 ${post.starred ? 'fill-current' : ''}`} />
                          <span>{post.starred ? 'Starred' : 'Star'}</span>
                        </button>

                        {post.state === 'Ready' && (
                          <>
                            <a
                              href={safeHttpUrl(post.url)}
                              target="_blank"
                              rel="noopener noreferrer"
                              className="flex min-h-[42px] items-center justify-center gap-1 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/40 px-2 text-xs font-medium text-[var(--jj-muted)] transition-colors hover:text-[var(--jj-text)] whitespace-nowrap"
                            >
                              <FolderOpen className="h-3.5 w-3.5" />
                              Page
                            </a>
                            <button
                              type="button"
                              onClick={() => setDeleteTarget(post)}
                              className="flex min-h-[42px] items-center justify-center gap-1 rounded-lg border border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 px-2 text-xs font-medium text-[var(--jj-danger)] transition-colors hover:bg-[var(--jj-danger)]/20 whitespace-nowrap"
                            >
                              <Trash2 className="h-3.5 w-3.5" />
                              Delete
                            </button>
                          </>
                        )}

                        {(post.state === 'Remote' || post.state === 'Failed') && (
                          <>
                            <button
                              type="button"
                              onClick={() => onAction({ action: 'download', id: post.id })}
                              className="flex min-h-[42px] items-center justify-center gap-1 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/40 px-2 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
                            >
                              {post.state === 'Failed' ? (
                                <RotateCcw className="h-3.5 w-3.5" />
                              ) : (
                                <Download className="h-3.5 w-3.5" />
                              )}
                              {post.state === 'Failed' ? 'Retry' : 'Save'}
                            </button>
                            <a
                              href={safeHttpUrl(post.url)}
                              target="_blank"
                              rel="noopener noreferrer"
                              className="flex min-h-[42px] items-center justify-center gap-1 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/40 px-2 text-xs font-medium text-[var(--jj-muted)] transition-colors hover:text-[var(--jj-text)] whitespace-nowrap"
                            >
                              <ExternalLink className="h-3.5 w-3.5" />
                              Page
                            </a>
                          </>
                        )}

                        {(post.state === 'Queued' || post.state === 'Downloading') && (
                          <>
                            <button
                              type="button"
                              onClick={() => onAction({ action: 'cancel_download', id: post.id })}
                              className="flex min-h-[42px] items-center justify-center gap-1 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/40 px-2 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-warn)] whitespace-nowrap"
                            >
                              <X className="h-3.5 w-3.5" />
                              Cancel
                            </button>
                            <a
                              href={safeHttpUrl(post.url)}
                              target="_blank"
                              rel="noopener noreferrer"
                              className="flex min-h-[42px] items-center justify-center gap-1 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/40 px-2 text-xs font-medium text-[var(--jj-muted)] transition-colors hover:text-[var(--jj-text)] whitespace-nowrap"
                            >
                              <ExternalLink className="h-3.5 w-3.5" />
                              Page
                            </a>
                          </>
                        )}
                      </div>
                    </div>
                  </article>
                );
              })}
            </div>

            {visiblePosts.length > shownPosts.length && (
              <div className="flex justify-center pt-2">
                <button
                  type="button"
                  onClick={() => setLimit((n) => n + 40)}
                  className="min-h-[44px] rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] px-6 text-sm font-medium text-[var(--jj-text)] hover:border-[var(--jj-accent)] tabular-nums"
                >
                  Show more ({visiblePosts.length - shownPosts.length} remaining)
                </button>
              </div>
            )}
          </>
        )}
      </div>

      {/* Full-screen swipe feed */}
      <AnimatePresence>
        {feedOpen && viewerPostId && (
          <PostFeedViewer
            key="post-feed"
            ids={feedIds}
            startId={viewerPostId}
            posts={status.posts}
            onActiveChange={handleFeedActive}
            onExit={closeViewer}
            onAction={onAction}
          />
        )}
      </AnimatePresence>

      {/* Delete Confirmation Modal (replaces native confirm) */}
      <AnimatePresence>
        {deleteTarget && (
          <motion.div
            key="delete-post-bg"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setDeleteTarget(null)}
            className="fixed inset-0 z-50 flex items-end justify-center bg-black/75 backdrop-blur-sm sm:items-center sm:p-4"
          >
            <motion.div
              key="delete-post-dialog"
              initial={{ opacity: 0, y: 16 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: 16 }}
              onClick={(e) => e.stopPropagation()}
              className="w-full rounded-t-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-5 sm:max-w-sm sm:rounded-2xl"
            >
              <h3 className="text-base font-semibold text-[var(--jj-text)]">Delete saved post?</h3>
              <p className="mt-1.5 text-sm text-[var(--jj-muted)]">
                Moves the downloaded file for <span className="text-[var(--jj-text)]">@{deleteTarget.account}</span> to the recycle bin and hides this post.
              </p>
              <div className="pb-safe mt-5 flex justify-end gap-2">
                <button
                  type="button"
                  onClick={() => setDeleteTarget(null)}
                  className="min-h-[44px] rounded-lg border border-[var(--jj-border)] px-4 text-xs font-medium text-[var(--jj-text)]"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const id = deleteTarget.id;
                    setDeleteTarget(null);
                    if (viewerPostId === id) closeViewer();
                    await onAction({ action: 'delete', id });
                  }}
                  className="min-h-[44px] rounded-lg bg-[var(--jj-danger)] px-4 text-xs font-semibold text-white"
                >
                  Delete file
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
