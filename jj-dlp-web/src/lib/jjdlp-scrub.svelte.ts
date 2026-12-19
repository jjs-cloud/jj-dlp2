export const SCRUB_STEP_S = 15;
export const DOUBLE_TAP_MS = 260;
export const SCRUB_COMMIT_MS = 700;
export const SCRUB_LINGER_MS = 450;

type Side = 1 | -1;
type TapEvent = MouseEvent & { currentTarget: HTMLElement };

function stopTimer(timer: number | null): null {
  if (timer !== null) window.clearTimeout(timer);
  return null;
}

/**
 * Double-tap the left/right half to scrub 15s per tap, applied once taps stop.
 * `onSingleTap` runs for ordinary taps; return a function to defer it until the double-tap window passes.
 */
export class TapScrub {
  total = $state<number | null>(null);
  #video: () => HTMLVideoElement | undefined;
  #onSingleTap: () => (() => void) | void;
  #active = false;
  #sum = 0;
  #last: { t: number; side: Side } | null = null;
  #pauseTimer: number | null = null;
  #commitTimer: number | null = null;
  #lingerTimer: number | null = null;

  constructor(video: () => HTMLVideoElement | undefined, enabled: () => boolean, onSingleTap: () => (() => void) | void) {
    this.#video = video;
    this.#onSingleTap = onSingleTap;
    $effect(() => {
      enabled();
      return () => this.#reset();
    });
  }

  #reset() {
    this.#pauseTimer = stopTimer(this.#pauseTimer);
    this.#commitTimer = stopTimer(this.#commitTimer);
    this.#lingerTimer = stopTimer(this.#lingerTimer);
    this.#active = false;
    this.#sum = 0;
    this.#last = null;
    this.total = null;
  }

  #commit() {
    const v = this.#video();
    const added = this.#sum;
    this.#active = false;
    this.#sum = 0;
    this.#commitTimer = stopTimer(this.#commitTimer);
    if (v && added !== 0) {
      const dur = Number.isFinite(v.duration) ? v.duration : Infinity;
      v.currentTime = Math.max(0, Math.min(v.currentTime + added, dur - 0.1));
    }
    this.#lingerTimer = window.setTimeout(() => {
      this.#lingerTimer = null;
      this.total = null;
    }, SCRUB_LINGER_MS);
  }

  #add(side: Side) {
    this.#lingerTimer = stopTimer(this.#lingerTimer);
    this.#commitTimer = stopTimer(this.#commitTimer);
    this.#active = true;
    this.#sum += side * SCRUB_STEP_S;
    this.total = this.#sum;
    this.#commitTimer = window.setTimeout(() => this.#commit(), SCRUB_COMMIT_MS);
  }

  handleTap = (e: TapEvent) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const side: Side = e.clientX - rect.left < rect.width / 2 ? -1 : 1;
    if (this.#active) {
      this.#add(side);
      return;
    }
    const now = performance.now();
    const last = this.#last;
    if (last && last.side === side && now - last.t < DOUBLE_TAP_MS) {
      this.#last = null;
      this.#pauseTimer = stopTimer(this.#pauseTimer);
      this.#add(side);
      return;
    }
    this.#pauseTimer = stopTimer(this.#pauseTimer);
    this.#last = { t: now, side };
    const deferred = this.#onSingleTap();
    if (deferred) {
      this.#pauseTimer = window.setTimeout(() => {
        this.#pauseTimer = null;
        deferred();
      }, DOUBLE_TAP_MS);
    }
  };
}
