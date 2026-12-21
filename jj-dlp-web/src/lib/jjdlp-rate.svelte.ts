import { FAST_RATE, PILL_MS } from './jjdlp-hold';

/** Normal/fast playback rate toggle and the short pill that announces the new rate. */
export class RateToggle {
  rate = $state(1);
  pill = $state<{ id: number; text: string } | null>(null);
  #seq = 0;

  constructor() {
    $effect(() => {
      if (!this.pill) return;
      const t = window.setTimeout(() => (this.pill = null), PILL_MS);
      return () => window.clearTimeout(t);
    });
  }

  /** Switches to `target`, or back to normal speed when already at it. */
  toggle = (target: number = FAST_RATE) => {
    const next = this.rate === target ? 1 : target;
    this.rate = next;
    this.#seq += 1;
    this.pill = { id: this.#seq, text: `${next}x` };
  };
}
