export const ZOOM_MAX = 5;
export const CLEAR_RATIO = 1.1;
export const UNCLEAR_RATIO = 0.9;
export const ZOOM_START_RATIO = 1.25;
export const CLICK_GUARD_MS = 350;

interface Pt {
  x: number;
  y: number;
}

interface Pinch {
  d0: number;
  s0: number;
  m0: Pt;
  t0: Pt;
  c: Pt;
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Two-finger pinch on a media element: a small spread clears the UI, a larger one zooms; one finger pans while zoomed. */
export class PinchZoom {
  scale = $state(1);
  tx = $state(0);
  ty = $state(0);
  clear = $state(false);
  gesturing = $state(false);
  #enabled: () => boolean;
  #onPinchStart: () => void;
  #pinch: Pinch | null = null;
  #pan: Pt | null = null;
  #panMoved = false;
  #lastEnd = 0;
  #size: Pt = { x: 0, y: 0 };

  constructor(enabled: () => boolean, onPinchStart: () => void = () => {}) {
    this.#enabled = enabled;
    this.#onPinchStart = onPinchStart;
  }

  get zoomed(): boolean {
    return this.scale > 1;
  }

  get hidden(): boolean {
    return this.scale > 1 || this.clear;
  }

  get locked(): boolean {
    return this.scale > 1 || this.gesturing;
  }

  get style(): string {
    if (this.scale <= 1) return '';
    return `transform: translate(${this.tx}px, ${this.ty}px) scale(${this.scale}); will-change: transform;`;
  }

  /** True during and just after a pinch or pan, so the click that ends it can be ignored. */
  recentGesture = (): boolean => this.gesturing || performance.now() - this.#lastEnd < CLICK_GUARD_MS;

  reset = () => {
    this.scale = 1;
    this.tx = 0;
    this.ty = 0;
    this.clear = false;
    this.gesturing = false;
    this.#pinch = null;
    this.#pan = null;
    this.#panMoved = false;
  };

  #clampPan() {
    const maxX = ((this.scale - 1) * this.#size.x) / 2;
    const maxY = ((this.scale - 1) * this.#size.y) / 2;
    this.tx = clamp(this.tx, -maxX, maxX);
    this.ty = clamp(this.ty, -maxY, maxY);
  }

  #apply(a: Touch, b: Touch) {
    const p = this.#pinch;
    if (!p) return;
    const d = Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
    const m = { x: (a.clientX + b.clientX) / 2, y: (a.clientY + b.clientY) / 2 };
    const r = p.d0 > 0 ? d / p.d0 : 1;
    let s: number;
    if (p.s0 > 1) {
      s = p.s0 * r;
    } else {
      s = r >= ZOOM_START_RATIO ? 1 + (r - ZOOM_START_RATIO) : 1;
      if (r >= CLEAR_RATIO) this.clear = true;
      else if (r <= UNCLEAR_RATIO) this.clear = false;
    }
    s = Math.min(ZOOM_MAX, s);
    if (s <= 1) {
      this.scale = 1;
      this.tx = 0;
      this.ty = 0;
      if (p.s0 > 1) this.clear = false;
      return;
    }
    const k = s / p.s0;
    this.tx = m.x - p.c.x - k * (p.m0.x - p.c.x - p.t0.x);
    this.ty = m.y - p.c.y - k * (p.m0.y - p.c.y - p.t0.y);
    this.scale = s;
    this.#clampPan();
  }

  /** Attaches the touch listeners to the element that is zoomed. */
  action = (node: HTMLElement) => {
    const mine = (e: TouchEvent): Touch[] => Array.from(e.touches).filter((t) => node.contains(t.target as Node));

    const onStart = (e: TouchEvent) => {
      if (!this.#enabled()) return;
      const ts = mine(e);
      if (ts.length >= 2) {
        if (e.cancelable) e.preventDefault();
        const rect = node.getBoundingClientRect();
        const [a, b] = ts;
        this.#size = { x: rect.width, y: rect.height };
        this.#pinch = {
          d0: Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY),
          s0: this.scale,
          m0: { x: (a.clientX + b.clientX) / 2, y: (a.clientY + b.clientY) / 2 },
          t0: { x: this.tx, y: this.ty },
          c: { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 },
        };
        this.#pan = null;
        this.gesturing = true;
        this.#onPinchStart();
      } else if (ts.length === 1 && this.scale > 1) {
        const rect = node.getBoundingClientRect();
        this.#size = { x: rect.width, y: rect.height };
        this.#pan = { x: ts[0].clientX, y: ts[0].clientY };
        this.#panMoved = false;
      }
    };

    const onMove = (e: TouchEvent) => {
      if (!this.#enabled()) return;
      const ts = mine(e);
      if (this.#pinch && ts.length >= 2) {
        if (e.cancelable) e.preventDefault();
        this.#apply(ts[0], ts[1]);
      } else if (this.#pan && ts.length === 1 && this.scale > 1) {
        if (e.cancelable) e.preventDefault();
        const t = ts[0];
        const dx = t.clientX - this.#pan.x;
        const dy = t.clientY - this.#pan.y;
        this.#pan = { x: t.clientX, y: t.clientY };
        if (dx !== 0 || dy !== 0) this.#panMoved = true;
        this.tx += dx;
        this.ty += dy;
        this.#clampPan();
      }
    };

    const onEnd = (e: TouchEvent) => {
      const ts = mine(e);
      if (this.#pinch && ts.length < 2) {
        this.#pinch = null;
        this.gesturing = false;
        this.#lastEnd = performance.now();
        if (this.scale <= 1) {
          this.scale = 1;
          this.tx = 0;
          this.ty = 0;
          this.#pan = null;
        } else if (ts.length === 1) {
          this.#pan = { x: ts[0].clientX, y: ts[0].clientY };
          this.#panMoved = true;
        }
        return;
      }
      if (this.#pan && ts.length === 0) {
        if (this.#panMoved) this.#lastEnd = performance.now();
        this.#pan = null;
        this.#panMoved = false;
      }
    };

    const stopGesture = (e: Event) => {
      if (e.cancelable) e.preventDefault();
    };

    node.addEventListener('touchstart', onStart, { passive: false });
    node.addEventListener('touchmove', onMove, { passive: false });
    node.addEventListener('touchend', onEnd);
    node.addEventListener('touchcancel', onEnd);
    node.addEventListener('gesturestart', stopGesture);
    node.addEventListener('gesturechange', stopGesture);
    return {
      destroy: () => {
        node.removeEventListener('touchstart', onStart);
        node.removeEventListener('touchmove', onMove);
        node.removeEventListener('touchend', onEnd);
        node.removeEventListener('touchcancel', onEnd);
        node.removeEventListener('gesturestart', stopGesture);
        node.removeEventListener('gesturechange', stopGesture);
      },
    };
  };
}
