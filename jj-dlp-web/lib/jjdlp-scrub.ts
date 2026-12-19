'use client';

import { useCallback, useEffect, useRef, useState } from 'react';
import type { MouseEvent as ReactMouseEvent, RefObject } from 'react';

export const SCRUB_STEP_S = 15;
export const DOUBLE_TAP_MS = 260;
export const SCRUB_COMMIT_MS = 700;
export const SCRUB_LINGER_MS = 450;

type Side = 1 | -1;

function clearTimer(ref: { current: number | null }) {
  if (ref.current !== null) {
    window.clearTimeout(ref.current);
    ref.current = null;
  }
}

/**
 * Double-tap the left/right half to scrub 15s per tap, applied once taps stop.
 * `onSingleTap` runs for ordinary taps; return a function to defer it until the double-tap window passes.
 */
export function useTapScrub(
  videoRef: RefObject<HTMLVideoElement | null>,
  enabled: boolean,
  onSingleTap: () => (() => void) | void,
) {
  const [total, setTotal] = useState<number | null>(null);
  const scrubRef = useRef({ active: false, total: 0 });
  const lastTapRef = useRef<{ t: number; side: Side } | null>(null);
  const pauseTimer = useRef<number | null>(null);
  const commitTimer = useRef<number | null>(null);
  const lingerTimer = useRef<number | null>(null);
  const singleTapRef = useRef(onSingleTap);
  useEffect(() => {
    singleTapRef.current = onSingleTap;
  }, [onSingleTap]);

  const reset = useCallback(() => {
    clearTimer(pauseTimer);
    clearTimer(commitTimer);
    clearTimer(lingerTimer);
    scrubRef.current = { active: false, total: 0 };
    lastTapRef.current = null;
    setTotal(null);
  }, []);

  useEffect(() => reset, [enabled, reset]);

  const commit = () => {
    const v = videoRef.current;
    const added = scrubRef.current.total;
    scrubRef.current = { active: false, total: 0 };
    clearTimer(commitTimer);
    if (v && added !== 0) {
      const dur = Number.isFinite(v.duration) ? v.duration : Infinity;
      v.currentTime = Math.max(0, Math.min(v.currentTime + added, dur - 0.1));
    }
    lingerTimer.current = window.setTimeout(() => {
      lingerTimer.current = null;
      setTotal(null);
    }, SCRUB_LINGER_MS);
  };

  const add = (side: Side) => {
    clearTimer(lingerTimer);
    clearTimer(commitTimer);
    const state = scrubRef.current;
    state.active = true;
    state.total += side * SCRUB_STEP_S;
    setTotal(state.total);
    commitTimer.current = window.setTimeout(commit, SCRUB_COMMIT_MS);
  };

  const handleTap = (e: ReactMouseEvent<HTMLElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const side: Side = e.clientX - rect.left < rect.width / 2 ? -1 : 1;
    if (scrubRef.current.active) {
      add(side);
      return;
    }
    const now = performance.now();
    const last = lastTapRef.current;
    if (last && last.side === side && now - last.t < DOUBLE_TAP_MS) {
      lastTapRef.current = null;
      clearTimer(pauseTimer);
      add(side);
      return;
    }
    clearTimer(pauseTimer);
    lastTapRef.current = { t: now, side };
    const deferred = singleTapRef.current();
    if (deferred) {
      pauseTimer.current = window.setTimeout(() => {
        pauseTimer.current = null;
        deferred();
      }, DOUBLE_TAP_MS);
    }
  };

  return { total, handleTap };
}
