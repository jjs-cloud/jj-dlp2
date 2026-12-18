'use client';

import { useEffect, useRef, useState } from 'react';
import type { RefObject } from 'react';

interface ScrubBarProps {
  videoRef: RefObject<HTMLVideoElement | null>;
  className?: string;
  showTimes?: boolean;
  /** The full length in seconds when it is known before the media reports it. */
  knownDuration?: number | null;
}

const PENDING_GIVE_UP_MS = 90_000;

function formatTime(secs: number): string {
  const total = Math.max(0, Math.floor(secs));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = s.toString().padStart(2, '0');
  return h > 0 ? `${h}:${m.toString().padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

/** How far the media can be played right now: the duration, or the end of the seekable range while the duration is unknown. */
function mediaEnd(v: HTMLVideoElement): number {
  if (Number.isFinite(v.duration) && v.duration > 0) return v.duration;
  return v.seekable.length > 0 ? v.seekable.end(v.seekable.length - 1) : 0;
}

/** Thin progress line that can be dragged to seek, with an optional time readout. */
export function ScrubBar({ videoRef, className = '', showTimes = false, knownDuration = null }: ScrubBarProps) {
  const trackRef = useRef<HTMLDivElement>(null);
  const fillRef = useRef<HTMLDivElement>(null);
  const timeRef = useRef<HTMLDivElement>(null);
  const draggingRef = useRef(false);
  const knownRef = useRef(0);
  const pendingRef = useRef<{ time: number; at: number } | null>(null);
  const [drag, setDrag] = useState<{ time: number; total: number } | null>(null);

  useEffect(() => {
    knownRef.current = knownDuration ?? 0;
  }, [knownDuration]);

  useEffect(() => {
    let raf = 0;
    const tick = () => {
      const v = videoRef.current;
      if (v) {
        const avail = mediaEnd(v);
        const total = Math.max(knownRef.current, avail);
        const pending = pendingRef.current;
        if (pending) {
          if (avail + 0.5 >= pending.time) {
            v.currentTime = pending.time;
            pendingRef.current = null;
          } else if (Date.now() - pending.at > PENDING_GIVE_UP_MS) {
            pendingRef.current = null;
          }
        }
        const shown = pendingRef.current ? pendingRef.current.time : v.currentTime;
        const fill = fillRef.current;
        if (fill && !draggingRef.current) {
          const frac = total > 0 ? shown / total : 0;
          fill.style.width = `${Math.min(1, Math.max(0, frac)) * 100}%`;
        }
        const time = timeRef.current;
        if (time) {
          const text = `${formatTime(shown)} / ${formatTime(total)}`;
          if (time.textContent !== text) time.textContent = text;
        }
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [videoRef]);

  const seek = (clientX: number) => {
    const v = videoRef.current;
    const track = trackRef.current;
    if (!v || !track) return;
    const avail = mediaEnd(v);
    const total = Math.max(knownRef.current, avail);
    if (total <= 0) return;
    const rect = track.getBoundingClientRect();
    const frac = rect.width > 0 ? Math.min(1, Math.max(0, (clientX - rect.left) / rect.width)) : 0;
    const target = frac * total;
    if (target > avail + 1) {
      pendingRef.current = { time: target, at: Date.now() };
    } else {
      pendingRef.current = null;
      v.currentTime = target;
    }
    if (fillRef.current) fillRef.current.style.width = `${frac * 100}%`;
    setDrag({ time: target, total });
  };

  const endDrag = () => {
    draggingRef.current = false;
    setDrag(null);
  };

  return (
    <div className={className}>
      {showTimes && <div ref={timeRef} className="mb-0.5 text-right text-xs tabular-nums text-white/70" />}
      <div
        className="pointer-events-auto relative flex h-6 touch-none items-end"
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
        {drag && !showTimes && (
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
    </div>
  );
}
