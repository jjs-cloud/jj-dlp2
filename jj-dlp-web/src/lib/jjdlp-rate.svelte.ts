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

  toggle = () => {
    const next = this.rate === FAST_RATE ? 1 : FAST_RATE;
    this.rate = next;
    this.#seq += 1;
    this.pill = { id: this.#seq, text: `${next}x` };
  };
}
