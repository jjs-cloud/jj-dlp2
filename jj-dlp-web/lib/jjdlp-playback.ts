import type { PlaybackMethod } from './jjdlp-hls';

const STORAGE_KEY = 'jjdlp_playback_methods_v1';

const VALID_METHODS: PlaybackMethod[] = ['direct', 'hls-copy', 'hls-encode'];

function isPlaybackMethod(value: unknown): value is PlaybackMethod {
  return typeof value === 'string' && (VALID_METHODS as string[]).includes(value);
}

function readAll(): Record<string, PlaybackMethod> {
  if (typeof window === 'undefined') return {};
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as unknown;
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {};
    const out: Record<string, PlaybackMethod> = {};
    for (const [key, value] of Object.entries(parsed as Record<string, unknown>)) {
      if (isPlaybackMethod(value)) out[key] = value;
    }
    return out;
  } catch {
    return {};
  }
}

/** The saved playback method for a media type key, if the user chose one. */
export function getPlaybackPreference(mediaKey: string | null | undefined): PlaybackMethod | null {
  if (!mediaKey) return null;
  return readAll()[mediaKey] ?? null;
}

/** Remembers the playback method for one media type across sessions. */
export function savePlaybackPreference(mediaKey: string, method: PlaybackMethod): void {
  if (typeof window === 'undefined' || !mediaKey) return;
  try {
    const all = readAll();
    all[mediaKey] = method;
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(all));
  } catch {
    // Ignore storage quota or restricted browsing contexts
  }
}
