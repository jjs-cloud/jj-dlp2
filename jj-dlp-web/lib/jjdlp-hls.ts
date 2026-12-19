'use client';

import { useCallback, useEffect, useRef, useState } from 'react';
import type { RefObject } from 'react';

export type HlsScope = 'files' | 'posts';

/** How a video is played: as the file, or as an HLS stream the host makes by copying or re-encoding it. */
export type Method = 'direct' | 'copy' | 'encode';
export type StreamMethod = 'copy' | 'encode';
/** Playback method names used by the standalone playback preference helpers. */
export type PlaybackMethod = 'direct' | 'hls-copy' | 'hls-encode';

export interface PlayInfo {
  /** The method to use until the person picks another one. */
  method: Method;
  growing: boolean;
  duration: number | null;
  canCopy: boolean;
  /** Identifies the kind of media, for remembering a method per kind. */
  mediaKey: string;
  /** The kind of media in words, such as `HEVC · 10-bit · 4:2:0 · AAC · MP4`. */
  mediaLabel: string;
  /** Optional structured media summary for alternate menu implementations. */
  media?: { summary?: string } | null;
}

const DIRECT: PlayInfo = {
  method: 'direct',
  growing: false,
  duration: null,
  canCopy: true,
  mediaKey: 'unknown',
  mediaLabel: 'Unknown format',
};
const PREFS_KEY = 'jjdlp_play_methods_v1';
const BUSY_RETRIES = 3;
const BUSY_DELAY_MS = 1000;
const END_SLACK_SECS = 5;

function isMethod(value: unknown): value is Method {
  return value === 'direct' || value === 'copy' || value === 'encode';
}

function readPrefs(): Record<string, Method> {
  try {
    const parsed: unknown = JSON.parse(window.localStorage.getItem(PREFS_KEY) ?? '{}');
    if (typeof parsed !== 'object' || parsed === null) return {};
    const prefs: Record<string, Method> = {};
    for (const [key, value] of Object.entries(parsed)) {
      if (isMethod(value)) prefs[key] = value;
    }
    return prefs;
  } catch {
    return {};
  }
}

/** The method the person picked for a kind of media, if any. */
export function loadMethodPref(mediaKey: string): Method | null {
  return readPrefs()[mediaKey] ?? null;
}

/** Remembers the method the person picked for a kind of media. */
export function saveMethodPref(mediaKey: string, method: Method): void {
  try {
    window.localStorage.setItem(PREFS_KEY, JSON.stringify({ ...readPrefs(), [mediaKey]: method }));
  } catch {
    // Storage can be unavailable; the choice then lasts until the page is closed.
  }
}

function prefersNativeHls(): boolean {
  const ua = navigator.userAgent;
  return /iPad|iPhone|iPod/.test(ua) || /^((?!chrome|android).)*safari/i.test(ua);
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

/** Asks the host how a file should be played, and what kind of media it is. */
export async function fetchPlayInfo(scope: HlsScope, id: string): Promise<PlayInfo> {
  try {
    const res = await fetch(`/api/${scope}/play/${encodeURIComponent(id)}`, { cache: 'no-store', credentials: 'same-origin' });
    if (!res.ok) return DIRECT;
    const data = (await res.json()) as {
      method?: string;
      growing?: boolean;
      duration?: number | null;
      can_copy?: boolean;
      media?: { key?: string; label?: string };
    };
    return {
      method: isMethod(data.method) ? data.method : 'direct',
      growing: data.growing === true,
      duration: typeof data.duration === 'number' ? data.duration : null,
      canCopy: data.can_copy !== false,
      mediaKey: data.media?.key ?? DIRECT.mediaKey,
      mediaLabel: data.media?.label ?? DIRECT.mediaLabel,
    };
  } catch {
    return DIRECT;
  }
}

/** Tells the host to stop a stream and delete its segments. */
export function stopHls(scope: HlsScope, id: string, method: StreamMethod): void {
  void fetch('/api/hls/stop', {
    method: 'POST',
    credentials: 'same-origin',
    keepalive: true,
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ scope, id, method }),
  }).catch(() => {});
}

/** Looks up how a file is played and lets the person change it; a change is remembered for that kind of media. */
export function usePlayMethod(scope: HlsScope, id: string, enabled: boolean) {
  const [info, setInfo] = useState<PlayInfo | null>(null);
  const [chosen, setChosen] = useState<Method | null>(null);

  useEffect(() => {
    if (!enabled) return;
    let cancelled = false;
    void fetchPlayInfo(scope, id).then((found) => {
      if (cancelled) return;
      setInfo(found);
      setChosen(loadMethodPref(found.mediaKey));
    });
    return () => {
      cancelled = true;
    };
  }, [scope, id, enabled]);

  const requested = chosen ?? info?.method ?? null;
  const method: Method | null = info && requested ? (requested === 'copy' && !info.canCopy ? 'encode' : requested) : null;

  const choose = useCallback(
    (next: Method) => {
      setChosen(next);
      if (info) saveMethodPref(info.mediaKey, next);
    },
    [info],
  );

  return { info, method, choose };
}

interface UseHlsVideoOptions {
  videoRef: RefObject<HTMLVideoElement | null>;
  enabled: boolean;
  scope: HlsScope;
  id: string;
  method: StreamMethod;
  onMessage: (message: string) => void;
  /** Called when the browser refuses to start playback. */
  onPlayBlocked?: () => void;
  /** Whether playback starts once the stream is attached (default true). */
  autoPlay?: boolean;
}

/** Plays a host-made HLS stream of a file in the video element while `enabled`, and stops the stream afterwards. */
export function useHlsVideo({ videoRef, enabled, scope, id, method, onMessage, onPlayBlocked, autoPlay = true }: UseHlsVideoOptions): void {
  const messageRef = useRef(onMessage);
  const blockedRef = useRef(onPlayBlocked);
  const autoPlayRef = useRef(autoPlay);
  useEffect(() => {
    messageRef.current = onMessage;
    blockedRef.current = onPlayBlocked;
    autoPlayRef.current = autoPlay;
  }, [onMessage, onPlayBlocked, autoPlay]);

  useEffect(() => {
    if (!enabled) return;
    const video = videoRef.current;
    if (!video) return;
    let cancelled = false;
    const handle: { player: { destroy: () => void } | null } = { player: null };
    const say = (message: string) => {
      if (!cancelled) messageRef.current(message);
    };
    const start = () => {
      if (!autoPlayRef.current) {
        say('');
        return;
      }
      void video.play().catch((err: unknown) => {
        if (!cancelled && err instanceof DOMException && err.name === 'NotAllowedError') blockedRef.current?.();
      });
    };
    const src = `/api/${scope}/hls/${encodeURIComponent(id)}/${method}/index.m3u8`;
    const load = () => fetch(src, { cache: 'no-store', credentials: 'same-origin' });
    say('Preparing stream…');

    void (async () => {
      try {
        let res = await load();
        for (let n = 0; n < BUSY_RETRIES && !cancelled && res.status === 429; n += 1) {
          await sleep(BUSY_DELAY_MS);
          res = await load();
        }
        if (cancelled) return;
        if (!res.ok) {
          say((await res.text()).trim() || `Host returned HTTP ${res.status}`);
          return;
        }
        const native = video.canPlayType('application/vnd.apple.mpegurl') !== '';
        const { default: Hls } = await import('hls.js');
        if (cancelled) return;
        if (native && (prefersNativeHls() || !Hls.isSupported())) {
          video.src = src;
          start();
        } else if (Hls.isSupported()) {
          const player = new Hls({ startPosition: 0 });
          handle.player = player;
          player.on(Hls.Events.ERROR, (_event, data) => {
            if (!data.fatal || cancelled) return;
            const nearEnd = Number.isFinite(video.duration) && video.currentTime >= video.duration - END_SLACK_SECS;
            if (!nearEnd) say('Playback stopped: the stream could not be read');
          });
          player.loadSource(src);
          player.attachMedia(video);
          start();
        } else {
          say('This browser cannot play this video');
        }
      } catch {
        say('jj-dlp host not reachable');
      }
    })();

    return () => {
      cancelled = true;
      handle.player?.destroy();
      video.removeAttribute('src');
      video.load();
      stopHls(scope, id, method);
    };
  }, [enabled, scope, id, method, videoRef]);
}
