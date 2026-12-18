'use client';

import { useEffect, useRef } from 'react';
import type { RefObject } from 'react';

export type HlsScope = 'files' | 'posts';

export interface PlayInfo {
  hls: boolean;
  growing: boolean;
  duration: number | null;
}

const DIRECT: PlayInfo = { hls: false, growing: false, duration: null };
const BUSY_RETRIES = 3;
const BUSY_DELAY_MS = 1000;
const END_SLACK_SECS = 5;

function prefersNativeHls(): boolean {
  const ua = navigator.userAgent;
  return /iPad|iPhone|iPod/.test(ua) || /^((?!chrome|android).)*safari/i.test(ua);
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

/** Asks the host how a file should be played: directly, or as a stream it makes with ffmpeg. */
export async function fetchPlayInfo(scope: HlsScope, id: string): Promise<PlayInfo> {
  try {
    const res = await fetch(`/api/${scope}/play/${encodeURIComponent(id)}`, { cache: 'no-store', credentials: 'same-origin' });
    if (!res.ok) return DIRECT;
    const data = (await res.json()) as { mode?: string; growing?: boolean; duration?: number | null };
    return {
      hls: data.mode === 'hls',
      growing: data.growing === true,
      duration: typeof data.duration === 'number' ? data.duration : null,
    };
  } catch {
    return DIRECT;
  }
}

/** Tells the host to stop the stream of a file and delete its segments. */
export function stopHls(scope: HlsScope, id: string): void {
  void fetch('/api/hls/stop', {
    method: 'POST',
    credentials: 'same-origin',
    keepalive: true,
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ scope, id }),
  }).catch(() => {});
}

interface UseHlsVideoOptions {
  videoRef: RefObject<HTMLVideoElement | null>;
  enabled: boolean;
  scope: HlsScope;
  id: string;
  onMessage: (message: string) => void;
}

/** Plays a host-made HLS stream of a file in the video element while `enabled`, and stops the stream afterwards. */
export function useHlsVideo({ videoRef, enabled, scope, id, onMessage }: UseHlsVideoOptions): void {
  const messageRef = useRef(onMessage);
  useEffect(() => {
    messageRef.current = onMessage;
  }, [onMessage]);

  useEffect(() => {
    if (!enabled) return;
    const video = videoRef.current;
    if (!video) return;
    let cancelled = false;
    const handle: { player: { destroy: () => void } | null } = { player: null };
    const say = (message: string) => {
      if (!cancelled) messageRef.current(message);
    };
    const src = `/api/${scope}/hls/${encodeURIComponent(id)}/index.m3u8`;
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
          void video.play().catch(() => {});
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
          void video.play().catch(() => {});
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
      stopHls(scope, id);
    };
  }, [enabled, scope, id, videoRef]);
}
