export const HOLD_MS = 300;
export const HOLD_SLOP_PX = 10;
export const FAST_RATE = 2;
export const SLOW_RATE = 0.5;
export const PILL_MS = 1000;

type PointerEv = PointerEvent & { currentTarget: HTMLElement };
export type HoldSide = 'left' | 'right';

/** Detects a press-and-hold on an element and calls `onHold` once the press has lasted long enough. The right side starts at `zoneStart`; the left side ends at `leftZoneEnd` (0 turns it off). */
export class Hold {
  #enabled: () => boolean;
  #onHold: (side: HoldSide) => void;
  #zoneStart: number;
  #leftZoneEnd: number;
  #timer: number | null = null;
  #origin: { x: number; y: number } | null = null;
  #held = false;

  constructor(enabled: () => boolean, onHold: (side: HoldSide) => void, zoneStart = 0, leftZoneEnd = 0) {
    this.#enabled = enabled;
    this.#onHold = onHold;
    this.#zoneStart = zoneStart;
    this.#leftZoneEnd = leftZoneEnd;
  }

  #clear() {
    if (this.#timer !== null) {
      window.clearTimeout(this.#timer);
      this.#timer = null;
    }
  }

  /** Cancels a pending hold; call when the element goes away. */
  destroy = () => this.#clear();

  /** True once after a hold, so the click that ends the hold can be ignored. */
  consumeHold = (): boolean => {
    if (!this.#held) return false;
    this.#held = false;
    return true;
  };

  handlers = {
    onpointerdown: (e: PointerEv) => {
      this.#held = false;
      if (!this.#enabled()) return;
      const rect = e.currentTarget.getBoundingClientRect();
      const frac = rect.width > 0 ? (e.clientX - rect.left) / rect.width : 0;
      let side: HoldSide;
      if (frac < this.#leftZoneEnd) side = 'left';
      else if (frac >= this.#zoneStart) side = 'right';
      else return;
      this.#origin = { x: e.clientX, y: e.clientY };
      this.#clear();
      this.#timer = window.setTimeout(() => {
        this.#timer = null;
        this.#held = true;
        this.#onHold(side);
      }, HOLD_MS);
    },
    onpointermove: (e: PointerEv) => {
      const o = this.#origin;
      if (o && this.#timer !== null && Math.hypot(e.clientX - o.x, e.clientY - o.y) > HOLD_SLOP_PX) this.#clear();
    },
    onpointerup: () => this.#end(),
    onpointercancel: () => this.#end(),
    onpointerleave: () => this.#end(),
    oncontextmenu: (e: Event) => e.preventDefault(),
  };

  #end() {
    this.#clear();
    this.#origin = null;
  }
}
