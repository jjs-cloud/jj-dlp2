'use client';

import { useEffect, useRef, useState } from 'react';
import type { FileItem } from '@/lib/jjdlp-types';
import { ScrubBar } from './ScrubBar';

interface FileVideoProps {
  file: FileItem;
}

type Mode = 'direct' | 'hls';

interface PlayState {
  mode: Mode;
  growing: boolean;
  duration: number | null;
}

const BEHIND_LIVE_SECS = 12;
const END_SLACK_SECS = 5;

function prefersNativeHls(): boolean {
  const ua = navigator.userAgent;
  return /iPad|iPhone|iPod/.test(ua) || /^((?!chrome|android).)*safari/i.test(ua);
}

function stopSession(id: string): void {
  void fetch('/api/files/action', {
    method: 'POST',
    credentials: 'same-origin',
    keepalive: true,
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ action: 'hls_stop', id }),
  }).catch(() => {});
}

export function FileVideo({ file }: FileVideoProps) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const [play, setPlay] = useState<PlayState | null>(null);
  const [message, setMessage] = useState('');
  const [behind, setBehind] = useState(false);
  const mode = play?.mode;
  const growing = play?.growing ?? false;

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const res = await fetch(`/api/files/play/${file.id}`, { cache: 'no-store', credentials: 'same-origin' });
        if (!res.ok) throw new Error('play info');
        const data = (await res.json()) as { mode?: string; growing?: boolean; duration?: number | null };
        if (!cancelled) {
          setPlay({
            mode: data.mode === 'hls' ? 'hls' : 'direct',
            growing: data.growing === true,
            duration: typeof data.duration === 'number' ? data.duration : null,
          });
        }
      } catch {
        if (!cancelled) setPlay({ mode: 'direct', growing: false, duration: null });
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [file.id]);

  useEffect(() => {
    if (mode !== 'hls') return;
    const video = videoRef.current;
    if (!video) return;
    let cancelled = false;
    const handle: { player: { destroy: () => void } | null } = { player: null };
    const src = `/api/files/hls/${file.id}/index.m3u8`;
    setMessage('Preparing stream…');

    void (async () => {
      try {
        const res = await fetch(src, { cache: 'no-store', credentials: 'same-origin' });
        if (cancelled) return;
        if (!res.ok) {
          setMessage((await res.text()).trim() || `Host returned HTTP ${res.status}`);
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
            if (!nearEnd) setMessage('Playback stopped: the stream could not be read');
          });
          player.loadSource(src);
          player.attachMedia(video);
          void video.play().catch(() => {});
        } else {
          setMessage('This browser cannot play this recording');
        }
      } catch {
        if (!cancelled) setMessage('jj-dlp host not reachable');
      }
    })();

    return () => {
      cancelled = true;
      handle.player?.destroy();
      video.removeAttribute('src');
      video.load();
      stopSession(file.id);
    };
  }, [mode, file.id]);

  const handleTimeUpdate = () => {
    const video = videoRef.current;
    if (!video || !growing || video.seekable.length === 0) return;
    const edge = video.seekable.end(video.seekable.length - 1);
    setBehind(edge - video.currentTime > BEHIND_LIVE_SECS);
  };

  const goLive = () => {
    const video = videoRef.current;
    if (!video || video.seekable.length === 0) return;
    video.currentTime = video.seekable.end(video.seekable.length - 1);
    void video.play().catch(() => {});
  };

  const handleError = () => {
    if (mode === 'direct') setPlay((p) => ({ mode: 'hls', growing: false, duration: p?.duration ?? null }));
  };

  if (!play) {
    return <p className="w-full text-center text-sm text-white/70">Loading…</p>;
  }

  return (
    <div className="flex h-full w-full flex-col">
      <div className="relative flex min-h-0 flex-1 items-center justify-center">
        <video
          key={`${file.id}:${play.mode}`}
          ref={videoRef}
          src={play.mode === 'direct' ? `/api/files/media/${file.id}` : undefined}
          controls
          autoPlay
          playsInline
          preload="metadata"
          onError={handleError}
          onPlaying={() => setMessage('')}
          onTimeUpdate={handleTimeUpdate}
          className="file-video max-h-full w-full"
        />
        {message && (
          <p className="pointer-events-none absolute inset-x-6 top-1/2 -translate-y-1/2 text-center text-sm text-white/80">
            {message}
          </p>
        )}
        {growing && behind && !message && (
          <button
            type="button"
            onClick={goLive}
            className="absolute right-3 top-3 rounded-full bg-red-600 px-3 py-1.5 text-xs font-semibold text-white shadow-lg"
          >
            Go live
          </button>
        )}
      </div>
      <ScrubBar
        key={`${file.id}:${play.mode}`}
        videoRef={videoRef}
        showTimes
        knownDuration={play.duration}
        className="w-full shrink-0 px-3 pb-[max(0.5rem,env(safe-area-inset-bottom))]"
      />
    </div>
  );
}
