import { createSubscriber } from 'svelte/reactivity';

/** Current unix seconds that refreshes on an interval, which runs only while something reads it. */
class Clock {
  #subscribe: () => void;

  constructor(ms: number) {
    this.#subscribe = createSubscriber((update) => {
      const id = setInterval(update, ms);
      return () => clearInterval(id);
    });
  }

  get now(): number {
    this.#subscribe();
    return Math.floor(Date.now() / 1000);
  }
}

export const slowClock = new Clock(30_000);
export const secondClock = new Clock(1_000);
