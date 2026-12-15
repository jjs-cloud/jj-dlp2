'use client';

import { useEffect } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import {
  Check,
  Download,
  ExternalLink,
  Eye,
  EyeOff,
  Maximize2,
  MonitorPlay,
  Play,
  Sparkles,
  Star,
  Trash2,
  X,
} from 'lucide-react';
import { PostItem, PostsActionPayload } from '@/lib/jjdlp-types';
import { safeHttpUrl } from '@/lib/jjdlp-url';
import { PostThumbPreview } from './PostThumbPreview';

interface MediaLightboxModalProps {
  post: PostItem | null;
  onClose: () => void;
  onAction: (payload: PostsActionPayload) => Promise<void>;
  onAskDelete: (post: PostItem) => void;
  onOpenFeed: () => void;
  feedOpen: boolean;
}

export function MediaLightboxModal({
  post,
  onClose,
  onAction,
  onAskDelete,
  onOpenFeed,
  feedOpen,
}: MediaLightboxModalProps) {
  useEffect(() => {
    if (!post || feedOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [post, onClose, feedOpen]);

  const isVideo = post ? !post.photo : false;
  const canStreamFile = Boolean(post && post.state === 'Ready' && post.has_media);

  return (
    <AnimatePresence>
      {post && (
        <motion.div
          key="lightbox-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.16 }}
          onClick={onClose}
          className="fixed inset-0 z-50 flex items-end justify-center bg-black/75 backdrop-blur-sm sm:items-center sm:p-4"
        >
          <motion.div
            key="lightbox-sheet"
            initial={{ opacity: 0, y: 24 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 24 }}
            transition={{ duration: 0.18, ease: [0.16, 1, 0.3, 1] }}
            onClick={(e) => e.stopPropagation()}
            role="dialog"
            aria-modal="true"
            aria-label={post.title || 'Post media viewer'}
            className="flex max-h-[92dvh] w-full flex-col overflow-hidden rounded-t-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] text-[var(--jj-text)] sm:max-w-2xl sm:rounded-2xl"
          >
            <div className="flex items-center justify-between gap-3 border-b border-[var(--jj-border)] px-4 py-3">
              <div className="min-w-0">
                <p className="truncate text-sm font-semibold text-[var(--jj-text)]">
                  @{post.account}
                  <span className="mx-1.5 text-[var(--jj-muted)]">·</span>
                  <span className="font-normal text-[var(--jj-muted)]">{post.site_name}</span>
                </p>
              </div>
              <button
                type="button"
                onClick={onClose}
                aria-label="Close viewer"
                className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg border border-transparent text-[var(--jj-muted)] transition-colors hover:border-[var(--jj-border)] hover:text-[var(--jj-text)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--jj-accent)]"
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            <div className="overflow-y-auto p-4">
              <button
                type="button"
                onClick={onOpenFeed}
                aria-label="Open full-screen viewer"
                className="group relative mx-auto block aspect-[3/4] max-h-[52dvh] w-full max-w-sm overflow-hidden rounded-xl border border-[var(--jj-border)] bg-black focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--jj-accent)]"
              >
                {canStreamFile && !isVideo ? (
                  <img
                    src={`/api/posts/media/${encodeURIComponent(post.id)}`}
                    alt={post.title || post.account}
                    referrerPolicy="no-referrer"
                    className="h-full w-full object-contain"
                  />
                ) : (
                  <PostThumbPreview post={post} />
                )}
                <span className="pointer-events-none absolute inset-0 flex items-center justify-center bg-black/20 transition-colors group-hover:bg-black/30">
                  <span className="flex h-14 w-14 items-center justify-center rounded-full bg-black/55 text-white">
                    {isVideo ? <Play className="h-7 w-7 fill-current" /> : <Maximize2 className="h-6 w-6" />}
                  </span>
                </span>
              </button>

              <div className="mt-4 space-y-2">
                <p className="text-sm leading-relaxed text-[var(--jj-text)]">
                  {post.title || '(no caption)'}
                </p>
                <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-[var(--jj-muted)] tabular-nums">
                  <span>State: {post.state}</span>
                  {post.hq && (
                    <>
                      <span aria-hidden="true">·</span>
                      <span className="text-[var(--jj-live)]">HQ tikwm</span>
                    </>
                  )}
                  {!canStreamFile && post.state === 'Ready' && (
                    <>
                      <span aria-hidden="true">·</span>
                      <span>Saved on host PC</span>
                    </>
                  )}
                </div>
                {post.error && (
                  <p className="rounded-lg border border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 px-3 py-2 text-xs text-[var(--jj-danger)]">
                    {post.error}
                  </p>
                )}
              </div>
            </div>

            <div className="pb-safe border-t border-[var(--jj-border)] bg-[var(--jj-bg)]/50 px-4 py-3">
              <div className="grid grid-cols-2 gap-2 sm:flex sm:flex-wrap sm:items-center">
                <button
                  type="button"
                  onClick={() => onAction({ action: 'set_viewed', ids: [post.id], viewed: !post.viewed })}
                  className="flex min-h-[44px] items-center justify-center gap-2 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface-hi)] px-3.5 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
                >
                  {post.viewed ? <EyeOff className="h-4 w-4" /> : <Eye className="h-4 w-4" />}
                  {post.viewed ? 'Mark Unviewed' : 'Mark Viewed'}
                </button>

                <button
                  type="button"
                  onClick={() => onAction({ action: 'set_starred', id: post.id, starred: !post.starred })}
                  className={`flex min-h-[44px] items-center justify-center gap-2 rounded-lg border px-3.5 text-xs font-medium transition-colors whitespace-nowrap ${
                    post.starred
                      ? 'border-[var(--jj-accent)] bg-[var(--jj-accent)]/15 text-[var(--jj-accent)]'
                      : 'border-[var(--jj-border)] bg-[var(--jj-surface-hi)] text-[var(--jj-text)] hover:border-[var(--jj-accent)]'
                  }`}
                >
                  <Star className={`h-4 w-4 ${post.starred ? 'fill-current' : ''}`} />
                  {post.starred ? 'Starred' : 'Star'}
                </button>

                {(post.state === 'Remote' || post.state === 'Failed') && (
                  <button
                    type="button"
                    onClick={() => onAction({ action: 'download', id: post.id })}
                    className="flex min-h-[44px] items-center justify-center gap-2 rounded-lg bg-[var(--jj-accent)] px-3.5 text-xs font-semibold text-[#060913] transition-opacity hover:opacity-90 whitespace-nowrap"
                  >
                    <Download className="h-4 w-4" />
                    {post.state === 'Failed' ? 'Retry Save' : 'Save File'}
                  </button>
                )}

                {!post.photo && post.url.toLowerCase().includes('tiktok.com') && !post.hq && !post.hq_want && (
                  <button
                    type="button"
                    onClick={() => onAction({ action: 'download_hq', id: post.id })}
                    className="flex min-h-[44px] items-center justify-center gap-2 rounded-lg border border-[var(--jj-accent2)]/50 bg-[var(--jj-accent2)]/10 px-3.5 text-xs font-medium text-[var(--jj-accent2)] transition-colors hover:bg-[var(--jj-accent2)]/20 whitespace-nowrap"
                  >
                    <Sparkles className="h-4 w-4" />
                    Get HQ
                  </button>
                )}

                <button
                  type="button"
                  onClick={() => onAction({ action: 'play', id: post.id })}
                  className="flex min-h-[44px] items-center justify-center gap-2 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface-hi)] px-3.5 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
                >
                  <MonitorPlay className="h-4 w-4" />
                  Open on PC
                </button>

                <a
                  href={safeHttpUrl(post.url)}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="flex min-h-[44px] items-center justify-center gap-2 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface-hi)] px-3.5 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
                >
                  <ExternalLink className="h-4 w-4" />
                  Source Page
                </a>

                {post.state === 'Ready' && (
                  <button
                    type="button"
                    onClick={() => onAskDelete(post)}
                    className="flex min-h-[44px] items-center justify-center gap-2 rounded-lg border border-[var(--jj-danger)]/50 bg-[var(--jj-danger)]/10 px-3.5 text-xs font-medium text-[var(--jj-danger)] transition-colors hover:bg-[var(--jj-danger)]/20 whitespace-nowrap"
                  >
                    <Trash2 className="h-4 w-4" />
                    Delete
                  </button>
                )}

                {post.viewed && (
                  <span className="hidden items-center gap-1 text-xs text-[var(--jj-live)] sm:ml-auto sm:inline-flex">
                    <Check className="h-3.5 w-3.5" />
                    Viewed
                  </span>
                )}
              </div>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
