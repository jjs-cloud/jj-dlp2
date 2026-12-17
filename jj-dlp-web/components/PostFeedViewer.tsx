'use client';

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { PointerEvent as ReactPointerEvent, RefObject } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import {
  ChevronDown,
  ChevronLeft,
  ChevronUp,
  Download,
  Play,
  Star,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { PostItem, PostsActionPayload } from '@/lib/jjdlp-types';
import { PostThumbPreview } from './PostThumbPreview';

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

const HOLD_MS = 300;
const HOLD_ZONE_START = 0.62;
const HOLD_SLOP_PX = 10;
const FAST_RATE = 2;
const PILL_MS = 1000;

function formatTime(secs: number): string {
  const total = Math.max(0, Math.floor(secs));
  return `${Math.floor(total / 60)}:${(total % 60).toString().padStart(2, '0')}`;
}

interface ScrubBarProps {
  videoRef: RefObject<HTMLVideoElement | null>;
}

/** Thin always-visible progress line that can be dragged to seek. */
function ScrubBar({ videoRef }: ScrubBarProps) {
  const trackRef = useRef<HTMLDivElement>(null);
  const fillRef = useRef<HTMLDivElement>(null);
  const draggingRef = useRef(false);
  const [drag, setDrag] = useState<{ time: number; total: number } | null>(null);

  useEffect(() => {
    let raf = 0;
    const tick = () => {
      const v = videoRef.current;
      const fill = fillRef.current;
      if (v && fill && !draggingRef.current) {
        const d = v.duration;
        const frac = Number.isFinite(d) && d > 0 ? v.currentTime / d : 0;
        fill.style.width = `${Math.min(1, Math.max(0, frac)) * 100}%`;
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [videoRef]);

  const seek = (clientX: number) => {
    const v = videoRef.current;
    const track = trackRef.current;
    if (!v || !track || !Number.isFinite(v.duration) || v.duration <= 0) return;
    const rect = track.getBoundingClientRect();
    const frac = rect.width > 0 ? Math.min(1, Math.max(0, (clientX - rect.left) / rect.width)) : 0;
    v.currentTime = frac * v.duration;
    if (fillRef.current) fillRef.current.style.width = `${frac * 100}%`;
    setDrag({ time: frac * v.duration, total: v.duration });
  };

  const endDrag = () => {
    draggingRef.current = false;
    setDrag(null);
  };

  return (
    <div
      className="pointer-events-auto absolute inset-x-0 bottom-[env(safe-area-inset-bottom)] flex h-6 touch-none items-end"
      onPointerDown={(e) => {
        e.stopPropagation();
        e.currentTarget.setPointerCapture(e.pointerId);
        draggingRef.current = true;
        seek(e.clientX);
      }}
      onPointerMove={(e) => {
        if (draggingRef.current) seek(e.clientX);
      }}
      onPointerUp={(e) => {
        e.stopPropagation();
        endDrag();
      }}
      onPointerCancel={endDrag}
      onClick={(e) => e.stopPropagation()}
    >
      {drag && (
        <div className="pointer-events-none absolute bottom-full left-1/2 mb-2 -translate-x-1/2 rounded-md bg-black/70 px-2 py-0.5 text-xs tabular-nums text-white">
          {formatTime(drag.time)} / {formatTime(drag.total)}
        </div>
      )}
      <div
        ref={trackRef}
        className={`w-full bg-white/25 transition-[height] duration-100 ${drag ? 'h-1.5' : 'h-0.5'}`}
      >
        <div ref={fillRef} className="h-full bg-white" style={{ width: '0%' }} />
      </div>
    </div>
  );
}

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
  rate: number;
  onToggleRate: () => void;
  onAction: (payload: PostsActionPayload) => Promise<void>;
}

function FeedSlide({ post, active, near, muted, rate, onToggleRate, onAction }: FeedSlideProps) {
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
      rate={rate}
      onToggleRate={onToggleRate}
      onAction={onAction}
    />
  );
}

interface FeedSlideBodyProps {
  post: PostItem;
  active: boolean;
  muted: boolean;
  rate: number;
  onToggleRate: () => void;
  onAction: (payload: PostsActionPayload) => Promise<void>;
}

function FeedSlideBody({ post, active, muted, rate, onToggleRate, onAction }: FeedSlideBodyProps) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const [paused, setPaused] = useState(false);
  const activeNow = useRef(active);
  activeNow.current = active;
  const holdTimer = useRef<number | null>(null);
  const holdOrigin = useRef<{ x: number; y: number } | null>(null);
  const heldRef = useRef(false);

  const streamable = canStream(post);
  const isVideo = !post.photo;
  const mediaUrl = `/api/posts/media/${encodeURIComponent(post.id)}`;
  const thumbUrl = post.has_thumb ? `/api/posts/thumb/${encodeURIComponent(post.id)}` : undefined;
  const canSave = post.state === 'Remote' || post.state === 'Failed';

  useEffect(() => {
    const v = videoRef.current;
    if (v) v.muted = muted;
  }, [muted]);

  useEffect(() => {
    const v = videoRef.current;
    if (!v) return;
    v.defaultPlaybackRate = rate;
    v.playbackRate = rate;
  }, [rate, active, streamable]);

  useEffect(() => {
    const v = videoRef.current;
    if (!v) return;
    if (active) {
      v.muted = muted;
      v.play().catch((err: unknown) => {
        if (err instanceof DOMException && err.name === 'NotAllowedError' && activeNow.current) setPaused(true);
      });
    } else {
      v.pause();
      v.currentTime = 0;
    }
  }, [active]);

  const togglePlay = () => {
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) {
      v.muted = muted;
      v.play().catch(() => {});
    } else v.pause();
  };

  const clearHold = () => {
    if (holdTimer.current !== null) {
      window.clearTimeout(holdTimer.current);
      holdTimer.current = null;
    }
  };

  useEffect(() => clearHold, []);

  const handleMediaDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    heldRef.current = false;
    if (!isVideo || !streamable) return;
    const rect = e.currentTarget.getBoundingClientRect();
    if (e.clientX - rect.left < rect.width * HOLD_ZONE_START) return;
    holdOrigin.current = { x: e.clientX, y: e.clientY };
    clearHold();
    holdTimer.current = window.setTimeout(() => {
      holdTimer.current = null;
      heldRef.current = true;
      onToggleRate();
    }, HOLD_MS);
  };

  const handleMediaMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    const o = holdOrigin.current;
    if (o && holdTimer.current !== null && Math.hypot(e.clientX - o.x, e.clientY - o.y) > HOLD_SLOP_PX) clearHold();
  };

  const handleMediaEnd = () => {
    clearHold();
    holdOrigin.current = null;
  };

  const handleMediaClick = () => {
    if (heldRef.current) {
      heldRef.current = false;
      return;
    }
    togglePlay();
  };

  return (
    <section className={SLIDE_CLASS}>
      <div className="relative mx-auto h-full w-full sm:max-w-[36rem]">
        <div
          className="absolute inset-0 select-none [-webkit-touch-callout:none]"
          onClick={isVideo && streamable ? handleMediaClick : undefined}
          onPointerDown={handleMediaDown}
          onPointerMove={handleMediaMove}
          onPointerUp={handleMediaEnd}
          onPointerCancel={handleMediaEnd}
          onPointerLeave={handleMediaEnd}
          onContextMenu={(e) => e.preventDefault()}
        >
          {streamable ? (
            isVideo ? (
              <video
                ref={videoRef}
                src={mediaUrl}
                poster={thumbUrl}
                loop
                playsInline
                preload="auto"
                onPlay={() => setPaused(false)}
                onPause={() => setPaused(true)}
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

        {active && paused && isVideo && streamable && (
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

        {active && isVideo && streamable && <ScrubBar videoRef={videoRef} />}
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

  const showMute = Boolean(activePost && !activePost.photo && canStream(activePost));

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
            near={Math.abs(i - active) <= 1}
            muted={muted}
            rate={rate}
            onToggleRate={toggleRate}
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
        {showMute && (
          <button
            type="button"
            onClick={() => setMuted((m) => !m)}
            aria-label={muted ? 'Unmute' : 'Mute'}
            className={RAIL_BTN_CLASS}
          >
            {muted ? <VolumeX className="h-6 w-6" /> : <Volume2 className="h-6 w-6" />}
          </button>
        )}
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
