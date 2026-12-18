'use client';

import { useCallback, useEffect, useRef } from 'react';
import type { PointerEvent as ReactPointerEvent } from 'react';

export const HOLD_MS = 300;
export const HOLD_SLOP_PX = 10;
export const FAST_RATE = 2;
export const PILL_MS = 1000;

/** Detects a press-and-hold on an element and calls `onHold` once the press has lasted long enough. */
export function useHold(enabled: boolean, onHold: () => void, zoneStart = 0) {
  const timer = useRef<number | null>(null);
  const origin = useRef<{ x: number; y: number } | null>(null);
  const held = useRef(false);
  const onHoldRef = useRef(onHold);
  useEffect(() => {
    onHoldRef.current = onHold;
  }, [onHold]);

  const clear = useCallback(() => {
    if (timer.current !== null) {
      window.clearTimeout(timer.current);
      timer.current = null;
    }
  }, []);

  useEffect(() => clear, [clear]);

  const onPointerDown = (e: ReactPointerEvent<HTMLElement>) => {
    held.current = false;
    if (!enabled) return;
    const rect = e.currentTarget.getBoundingClientRect();
    if (e.clientX - rect.left < rect.width * zoneStart) return;
    origin.current = { x: e.clientX, y: e.clientY };
    clear();
    timer.current = window.setTimeout(() => {
      timer.current = null;
      held.current = true;
      onHoldRef.current();
    }, HOLD_MS);
  };

  const onPointerMove = (e: ReactPointerEvent<HTMLElement>) => {
    const o = origin.current;
    if (o && timer.current !== null && Math.hypot(e.clientX - o.x, e.clientY - o.y) > HOLD_SLOP_PX) clear();
  };

  const onPointerEnd = () => {
    clear();
    origin.current = null;
  };

  /** True once after a hold, so the click that ends the hold can be ignored. */
  const consumeHold = () => {
    if (!held.current) return false;
    held.current = false;
    return true;
  };

  return {
    handlers: {
      onPointerDown,
      onPointerMove,
      onPointerUp: onPointerEnd,
      onPointerCancel: onPointerEnd,
      onPointerLeave: onPointerEnd,
      onContextMenu: (e: { preventDefault: () => void }) => e.preventDefault(),
    },
    consumeHold,
  };
}
