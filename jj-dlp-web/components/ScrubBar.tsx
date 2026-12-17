'use client';

import { useEffect, useRef, useState } from 'react';
import type { RefObject } from 'react';

interface ScrubBarProps {
  videoRef: RefObject<HTMLVideoElement | null>;
  className?: string;
  showTimes?: boolean;
}

function formatTime(secs: number): string {
  const total = Math.max(0, Math.floor(secs));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = s.toString().padStart(2, '0');
  return h > 0 ? `${h}:${m.toString().padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

/** The length to scrub across: the duration, or the end of the seekable range while the duration is unknown. */
function mediaEnd(v: HTMLVideoElement): number {
  if (Number.isFinite(v.duration) && v.duration > 0) return v.duration;
  return v.seekable.length > 0 ? v.seekable.end(v.seekable.length - 1) : 0;
}

/** Thin progress line that can be dragged to seek, with an optional time readout. */
export function ScrubBar({ videoRef, className = '', showTimes = false }: ScrubBarProps) {
  const trackRef = useRef<HTMLDivElement>(null);
  const fillRef = useRef<HTMLDivElement>(null);
  const timeRef = useRef<HTMLDivElement>(null);
  const draggingRef = useRef(false);
  const [drag, setDrag] = useState<{ time: number; total: number } | null>(null);

  useEffect(() => {
    let raf = 0;
    const tick = () => {
      const v = videoRef.current;
      if (v) {
        const end = mediaEnd(v);
        const fill = fillRef.current;
        if (fill && !draggingRef.current) {
          const frac = end > 0 ? v.currentTime / end : 0;
          fill.style.width = `${Math.min(1, Math.max(0, frac)) * 100}%`;
        }
        const time = timeRef.current;
        if (time) {
          const text = `${formatTime(v.currentTime)} / ${formatTime(end)}`;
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
    const end = mediaEnd(v);
    if (end <= 0) return;
    const rect = track.getBoundingClientRect();
    const frac = rect.width > 0 ? Math.min(1, Math.max(0, (clientX - rect.left) / rect.width)) : 0;
    v.currentTime = frac * end;
    if (fillRef.current) fillRef.current.style.width = `${frac * 100}%`;
    setDrag({ time: frac * end, total: end });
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
