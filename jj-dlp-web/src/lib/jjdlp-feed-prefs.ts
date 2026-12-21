const PREFS_KEY = 'jjdlp_feed_prefs_v1';

export interface FeedPrefs {
  muted: boolean;
  autoAdvance: boolean;
}

export const DEFAULT_FEED_PREFS: FeedPrefs = { muted: false, autoAdvance: false };

/** The saved feed viewer settings; anything missing or invalid falls back to its default. */
export function loadFeedPrefs(): FeedPrefs {
  try {
    const parsed: unknown = JSON.parse(window.localStorage.getItem(PREFS_KEY) ?? '{}');
    const p = typeof parsed === 'object' && parsed !== null ? (parsed as Partial<FeedPrefs>) : {};
    return {
      muted: typeof p.muted === 'boolean' ? p.muted : DEFAULT_FEED_PREFS.muted,
      autoAdvance: typeof p.autoAdvance === 'boolean' ? p.autoAdvance : DEFAULT_FEED_PREFS.autoAdvance,
    };
  } catch {
    return DEFAULT_FEED_PREFS;
  }
}

export function saveFeedPrefs(prefs: FeedPrefs): void {
  try {
    window.localStorage.setItem(PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // Storage can be unavailable; the choice then lasts until the viewer closes.
  }
}
