'use client';

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { MouseEvent as ReactMouseEvent, PointerEvent as ReactPointerEvent } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import {
  ChevronDown,
  ChevronLeft,
  ChevronUp,
  Download,
  Play,
  Star,
} from 'lucide-react';
import { PostItem, PostsActionPayload } from '@/lib/jjdlp-types';
import { PostThumbPreview } from './PostThumbPreview';
import { useHlsVideo, usePlayMethod } from '@/lib/jjdlp-hls';
import { FAST_RATE, PILL_MS, useHold } from '@/lib/jjdlp-hold';
import { MediaMenu } from './MediaMenu';
import { ScrubBar } from './ScrubBar';
import { ScrubOverlay } from './ScrubOverlay';
import { useTapScrub } from '@/lib/jjdlp-scrub';

interface PostFeedViewerProps {
  ids: string[];
  startId: string;
  posts: PostItem[];
  onActiveChange: (post: PostItem) => void;
  onExit: () => void;
  onAction: (payload: PostsActionPayload) => Promise<void>;
}

const SLIDE_CLASS = 'relative h-full w-full shrink-0 snap-start snap-always overflow-hidden bg-black';
const RAIL_BTN_CLASS =
  'pointer-events-auto flex h-12 w-12 items-center justify-center rounded-full bg-black/45 text-white backdrop-blur-sm transition-colors hover:bg-black/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--jj-accent)]';

/** True when the post has a saved file the viewer can play. */
export function canStream(post: PostItem): boolean {
  return post.state === 'Ready' && post.has_media;
}

const HOLD_ZONE_START = 0.62;
function stateNote(post: PostItem): string {
  switch (post.state) {
    case 'Ready':
      return 'Saved on host PC';
    case 'Queued':
      return 'Queued';
    case 'Downloading':
      return 'Downloading…';
    case 'Failed':
      return 'Download failed';
    default:
      return 'Not saved';
  }
}

interface FeedSlideProps {
  post: PostItem | null;
  active: boolean;
  near: boolean;
  muted: boolean;
  onToggleMute: () => void;
  rate: number;
  onToggleRate: () => void;
  stickyPaused: boolean;
  onStickyPausedChange: (paused: boolean) => void;
  onAction: (payload: PostsActionPayload) => Promise<void>;
}

function FeedSlide({ post, active, near, muted, onToggleMute, rate, onToggleRate, stickyPaused, onStickyPausedChange, onAction }: FeedSlideProps) {
  if (!post) {
    return (
      <section className={`${SLIDE_CLASS} flex items-center justify-center`}>
        <p className="text-sm text-white/60">Post no longer available</p>
      </section>
    );
  }
  if (!near) return <section className={SLIDE_CLASS} />;
  return (
    <FeedSlideBody
      post={post}
      active={active}
      muted={muted}
      onToggleMute={onToggleMute}
      rate={rate}
      onToggleRate={onToggleRate}
      stickyPaused={stickyPaused}
      onStickyPausedChange={onStickyPausedChange}
      onAction={onAction}
    />
  );
}

interface FeedSlideBodyProps {
  post: PostItem;
  active: boolean;
  muted: boolean;
  onToggleMute: () => void;
  rate: number;
  onToggleRate: () => void;
  stickyPaused: boolean;
  onStickyPausedChange: (paused: boolean) => void;
  onAction: (payload: PostsActionPayload) => Promise<void>;
}

function FeedSlideBody({ post, active, muted, onToggleMute, rate, onToggleRate, stickyPaused, onStickyPausedChange, onAction }: FeedSlideBodyProps) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const [paused, setPaused] = useState(false);
  const [message, setMessage] = useState('');
  const [forcedMute, setForcedMute] = useState(false);
  const activeNow = useRef(active);
  activeNow.current = active;
  const stickyNow = useRef(stickyPaused);
  stickyNow.current = stickyPaused;
  const mutedNow = useRef(muted);
  mutedNow.current = muted;

  const streamable = canStream(post);
  const isVideo = !post.photo;
  const mediaUrl = `/api/posts/media/${encodeURIComponent(post.id)}`;
  const thumbUrl = post.has_thumb ? `/api/posts/thumb/${encodeURIComponent(post.id)}` : undefined;
  const canSave = post.state === 'Remote' || post.state === 'Failed';

  const { info, method, choose } = usePlayMethod('posts', post.id, isVideo && streamable);
  const streamMethod = method === 'copy' || method === 'encode' ? method : null;

  useEffect(() => {
    setMessage('');
    setForcedMute(false);
  }, [active, method]);

  const playMutedFallback = useCallback(() => {
    const v = videoRef.current;
    if (!v || !activeNow.current) return;
    if (mutedNow.current) {
      setPaused(true);
      return;
    }
    v.muted = true;
    v.play().then(
      () => {
        if (activeNow.current) setForcedMute(true);
      },
      () => {
        if (activeNow.current) setPaused(true);
      },
    );
  }, []);

  const onPlayBlocked = playMutedFallback;

  useHlsVideo({
    videoRef,
    enabled: active && streamMethod !== null,
    scope: 'posts',
    id: post.id,
    method: streamMethod ?? 'copy',
    onMessage: setMessage,
    onPlayBlocked,
    autoPlay: !stickyPaused,
  });

  useEffect(() => {
    const v = videoRef.current;
    if (v) v.muted = muted;
    setForcedMute(false);
  }, [muted, method]);

  useEffect(() => {
    const v = videoRef.current;
    if (!v) return;
    v.defaultPlaybackRate = rate;
    v.playbackRate = rate;
  }, [rate, active, streamable, method]);

  useEffect(() => {
    const v = videoRef.current;
    if (!v) return;
    if (active) {
      v.muted = muted;
      if (stickyNow.current) {
        setPaused(true);
        return;
      }
      if (method !== 'direct') return;
      v.play().catch((err: unknown) => {
        if (err instanceof DOMException && err.name === 'NotAllowedError') playMutedFallback();
      });
    } else {
      v.pause();
      v.currentTime = 0;
    }
  }, [active, method, playMutedFallback]);

  const unmuteForced = () => {
    const v = videoRef.current;
    if (v) v.muted = false;
    setForcedMute(false);
  };

  const togglePlay = () => {
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) {
      onStickyPausedChange(false);
      v.muted = muted;
      v.play().catch(() => {});
    } else {
      onStickyPausedChange(true);
      v.pause();
    }
  };

  const hold = useHold(isVideo && streamable, onToggleRate, HOLD_ZONE_START);

  const scrub = useTapScrub(videoRef, active, () => {
    if (forcedMute) {
      unmuteForced();
      return;
    }
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) {
      togglePlay();
      return;
    }
    return () => {
      if (videoRef.current && !videoRef.current.paused) togglePlay();
    };
  });

  const handleMediaClick = (e: ReactMouseEvent<HTMLElement>) => {
    if (hold.consumeHold()) return;
    scrub.handleTap(e);
  };

  return (
    <section className={SLIDE_CLASS}>
      <div className="relative mx-auto h-full w-full sm:max-w-[36rem]">
        <div
          className="absolute inset-0 touch-manipulation select-none [-webkit-touch-callout:none]"
          onClick={isVideo && streamable ? handleMediaClick : undefined}
          {...hold.handlers}
        >
          {streamable ? (
            isVideo ? (
              <video
                ref={videoRef}
                key={method ?? 'pending'}
                src={method === 'direct' ? mediaUrl : undefined}
                poster={method === 'direct' ? thumbUrl : undefined}
                loop
                playsInline
                preload="auto"
                onPlay={() => setPaused(false)}
                onPause={() => setPaused(true)}
                onPlaying={() => setMessage('')}
                onError={() => {
                  if (method === 'direct' && activeNow.current) {
                    setMessage("Can't play this video directly. Try HLS Copy or HLS Encode in the menu at the top right.");
                  }
                }}
                className="h-full w-full object-contain"
              />
            ) : (
              <img
                src={mediaUrl}
                alt={post.title || post.account}
                referrerPolicy="no-referrer"
                draggable={false}
                className="h-full w-full object-contain"
              />
            )
          ) : (
            <div className="flex h-full w-full items-center justify-center p-6">
              <div className="relative aspect-[3/4] w-full max-w-xs overflow-hidden rounded-xl border border-white/10 bg-black">
                <PostThumbPreview post={post} />
              </div>
            </div>
          )}
        </div>

        {active && message && isVideo && streamable && (
          <p className="pointer-events-none absolute inset-x-8 top-1/2 -translate-y-1/2 text-center text-sm text-white/80">
            {message}
          </p>
        )}

        {active && forcedMute && !paused && !message && isVideo && streamable && (
          <p className="pointer-events-none absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 whitespace-nowrap rounded-full bg-black/60 px-4 py-2 text-sm font-semibold text-white backdrop-blur-sm">
            Tap to unmute
          </p>
        )}

        {active && isVideo && streamable && <ScrubOverlay total={scrub.total} />}

        {active && paused && !message && isVideo && streamable && (
          <Play className="pointer-events-none absolute left-1/2 top-1/2 h-16 w-16 -translate-x-1/2 -translate-y-1/2 fill-current text-white/80" />
        )}

        <div className="pointer-events-none absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/80 via-black/40 to-transparent pb-[calc(max(1rem,env(safe-area-inset-bottom))+0.5rem)] pl-4 pr-20 pt-20">
          <p className="truncate text-sm font-semibold text-white">
            @{post.account}
            <span className="mx-1.5 text-white/50">·</span>
            <span className="font-normal text-white/70">{post.site_name}</span>
          </p>
          {!streamable && (
            <p className="mt-0.5 text-xs font-medium text-white/80">{stateNote(post)}</p>
          )}
          {!streamable && post.error && (
            <p className="mt-0.5 line-clamp-3 text-xs text-[var(--jj-danger)]">{post.error}</p>
          )}
          <p className="mt-1 line-clamp-3 text-sm leading-snug text-white/90">
            {post.title || '(no caption)'}
          </p>
        </div>

        <div className="pointer-events-none absolute bottom-[calc(max(1.5rem,env(safe-area-inset-bottom))+1.5rem)] right-3 flex flex-col items-center gap-4">
          {canSave && (
            <button
              type="button"
              onClick={() => onAction({ action: 'download', id: post.id })}
              aria-label={post.state === 'Failed' ? 'Retry save' : 'Save file'}
              className={RAIL_BTN_CLASS}
            >
              <Download className="h-6 w-6" />
            </button>
          )}
          <button
            type="button"
            onClick={() => onAction({ action: 'set_starred', id: post.id, starred: !post.starred })}
            aria-label={post.starred ? 'Unstar' : 'Star'}
            className={`${RAIL_BTN_CLASS} ${post.starred ? 'text-[var(--jj-accent)]' : ''}`}
          >
            <Star className={`h-6 w-6 ${post.starred ? 'fill-current' : ''}`} />
          </button>
        </div>

        {active && isVideo && streamable && (
          <MediaMenu
            label={info?.mediaLabel ?? null}
            muted={muted || forcedMute}
            onToggleMute={forcedMute ? unmuteForced : onToggleMute}
            method={method}
            canCopy={info?.canCopy ?? true}
            onChoose={choose}
            className="absolute right-3 top-[max(0.75rem,env(safe-area-inset-top))] z-30"
          />
        )}

        {active && isVideo && streamable && (
          <ScrubBar
            videoRef={videoRef}
            knownDuration={info?.duration}
            className="pointer-events-none absolute inset-x-0 bottom-[env(safe-area-inset-bottom)]"
          />
        )}
      </div>
    </section>
  );
}

export function PostFeedViewer({
  ids,
  startId,
  posts,
  onActiveChange,
  onExit,
  onAction,
}: PostFeedViewerProps) {
  const scrollerRef = useRef<HTMLDivElement>(null);
  const [startIndex] = useState(() => Math.max(0, ids.indexOf(startId)));
  const [active, setActive] = useState(startIndex);
  const [muted, setMuted] = useState(false);
  const [stickyPaused, setStickyPaused] = useState(false);
  const [rate, setRate] = useState(1);
  const [pill, setPill] = useState<{ id: number; text: string } | null>(null);
  const rateRef = useRef(1);
  const pillSeq = useRef(0);
  const activeRef = useRef(startIndex);
  const rafRef = useRef(0);
  const swipeRef = useRef<{ x: number; y: number } | null>(null);

  const postMap = useMemo(() => new Map(posts.map((p) => [p.id, p])), [posts]);
  const postsRef = useRef(postMap);
  postsRef.current = postMap;
  const onActiveRef = useRef(onActiveChange);
  onActiveRef.current = onActiveChange;
  const onExitRef = useRef(onExit);
  onExitRef.current = onExit;

  useLayoutEffect(() => {
    const el = scrollerRef.current;
    if (el) el.scrollTop = startIndex * el.clientHeight;
  }, [startIndex]);

  const activePost = postMap.get(ids[active]) ?? null;
  const activeReady = activePost ? canStream(activePost) : false;

  useEffect(() => {
    const post = postsRef.current.get(ids[active]);
    if (post) onActiveRef.current(post);
  }, [active, ids, activeReady]);

  const toggleRate = useCallback(() => {
    const next = rateRef.current === FAST_RATE ? 1 : FAST_RATE;
    rateRef.current = next;
    setRate(next);
    pillSeq.current += 1;
    setPill({ id: pillSeq.current, text: `${next}x` });
  }, []);

  useEffect(() => {
    if (!pill) return;
    const t = window.setTimeout(() => setPill(null), PILL_MS);
    return () => window.clearTimeout(t);
  }, [pill]);

  const goTo = useCallback(
    (idx: number) => {
      const el = scrollerRef.current;
      if (!el) return;
      const target = Math.min(ids.length - 1, Math.max(0, idx));
      el.scrollTo({ top: target * el.clientHeight, behavior: 'smooth' });
    },
    [ids.length]
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' || e.key === 'ArrowLeft') {
        e.preventDefault();
        onExitRef.current();
      } else if (e.key === 'ArrowDown' || e.key === 'PageDown') {
        e.preventDefault();
        goTo(activeRef.current + 1);
      } else if (e.key === 'ArrowUp' || e.key === 'PageUp') {
        e.preventDefault();
        goTo(activeRef.current - 1);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [goTo]);

  useEffect(() => {
    const onResize = () => {
      const el = scrollerRef.current;
      if (el) el.scrollTop = activeRef.current * el.clientHeight;
    };
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);

  useEffect(() => () => cancelAnimationFrame(rafRef.current), []);

  const handleScroll = () => {
    if (rafRef.current) return;
    rafRef.current = requestAnimationFrame(() => {
      rafRef.current = 0;
      const el = scrollerRef.current;
      if (!el || el.clientHeight === 0) return;
      const idx = Math.min(ids.length - 1, Math.max(0, Math.round(el.scrollTop / el.clientHeight)));
      if (idx !== activeRef.current) {
        activeRef.current = idx;
        setActive(idx);
      }
    });
  };

  const handlePointerDown = (e: ReactPointerEvent) => {
    swipeRef.current = e.pointerType === 'mouse' ? null : { x: e.clientX, y: e.clientY };
  };

  const handlePointerUp = (e: ReactPointerEvent) => {
    const s = swipeRef.current;
    swipeRef.current = null;
    if (!s) return;
    const dx = e.clientX - s.x;
    const dy = e.clientY - s.y;
    if (dx > 80 && dx > Math.abs(dy) * 2) onExit();
  };


  return (
    <motion.div
      key="post-feed"
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.16 }}
      role="dialog"
      aria-modal="true"
      aria-label="Post feed"
      onPointerDown={handlePointerDown}
      onPointerUp={handlePointerUp}
      onPointerCancel={() => {
        swipeRef.current = null;
      }}
      className="fixed inset-0 z-[60] bg-black text-white"
    >
      <div
        ref={scrollerRef}
        onScroll={handleScroll}
        className="no-scrollbar h-full touch-pan-y snap-y snap-mandatory overflow-y-auto overscroll-contain"
      >
        {ids.map((id, i) => (
          <FeedSlide
            key={id}
            post={postMap.get(id) ?? null}
            active={i === active}
            // DIAG 1: neighbor slides are not mounted (was Math.abs(i - active) <= 1).
            near={i === active}
            muted={muted}
            onToggleMute={() => setMuted((m) => !m)}
            rate={rate}
            onToggleRate={toggleRate}
            stickyPaused={stickyPaused}
            onStickyPausedChange={setStickyPaused}
            onAction={onAction}
          />
        ))}
      </div>

      <div className="pointer-events-none absolute inset-x-0 top-0 flex justify-center pt-[max(0.75rem,env(safe-area-inset-top))]">
        <div className="flex h-12 items-center">
          <AnimatePresence>
            {pill && (
              <motion.div
                key={pill.id}
                initial={{ opacity: 0, scale: 0.9 }}
                animate={{ opacity: 1, scale: 1 }}
                exit={{ opacity: 0 }}
                transition={{ duration: 0.15 }}
                className="rounded-full bg-black/60 px-3 py-1 text-sm font-semibold tabular-nums text-white backdrop-blur-sm"
              >
                {pill.text}
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      </div>

      <div className="pointer-events-none absolute inset-x-0 top-0 flex items-start justify-between px-3 pt-[max(0.75rem,env(safe-area-inset-top))]">
        <button
          type="button"
          onClick={onExit}
          aria-label="Back to posts"
          className={RAIL_BTN_CLASS}
        >
          <ChevronLeft className="h-6 w-6" />
        </button>
      </div>

      <div className="pointer-events-none absolute right-4 top-1/2 hidden -translate-y-1/2 flex-col gap-3 md:flex">
        <button
          type="button"
          onClick={() => goTo(active - 1)}
          disabled={active <= 0}
          aria-label="Previous post"
          className={`${RAIL_BTN_CLASS} disabled:opacity-30`}
        >
          <ChevronUp className="h-6 w-6" />
        </button>
        <button
          type="button"
          onClick={() => goTo(active + 1)}
          disabled={active >= ids.length - 1}
          aria-label="Next post"
          className={`${RAIL_BTN_CLASS} disabled:opacity-30`}
        >
          <ChevronDown className="h-6 w-6" />
        </button>
      </div>
    </motion.div>
  );
}
