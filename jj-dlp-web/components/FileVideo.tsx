'use client';

import { useCallback, useEffect, useRef, useState } from 'react';
import type { FileItem } from '@/lib/jjdlp-types';
import { fetchPlayInfo, useHlsVideo } from '@/lib/jjdlp-hls';
import { FAST_RATE, PILL_MS, useHold } from '@/lib/jjdlp-hold';
import type { PlayInfo } from '@/lib/jjdlp-hls';
import { ScrubBar } from './ScrubBar';

interface FileVideoProps {
  file: FileItem;
}

const HOLD_ZONE_START = 0.62;

export function FileVideo({ file }: FileVideoProps) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const [play, setPlay] = useState<PlayInfo | null>(null);
  const [message, setMessage] = useState('');
  const [rate, setRate] = useState(1);
  const [pill, setPill] = useState<{ id: number; text: string } | null>(null);
  const rateRef = useRef(1);
  const pillSeq = useRef(0);
  const hls = play?.hls === true;

  useEffect(() => {
    let cancelled = false;
    void fetchPlayInfo('files', file.id).then((info) => {
      if (!cancelled) setPlay(info);
    });
    return () => {
      cancelled = true;
    };
  }, [file.id]);

  useHlsVideo({ videoRef, enabled: hls, scope: 'files', id: file.id, onMessage: setMessage });

  const toggleRate = useCallback(() => {
    const next = rateRef.current === FAST_RATE ? 1 : FAST_RATE;
    rateRef.current = next;
    setRate(next);
    pillSeq.current += 1;
    setPill({ id: pillSeq.current, text: `${next}x` });
  }, []);

  useEffect(() => {
    if (!pill) return;
    const t = window.setTimeout(() => setPill(null), PILL_MS);
    return () => window.clearTimeout(t);
  }, [pill]);

  const applyRate = useCallback(() => {
    const video = videoRef.current;
    if (!video) return;
    video.defaultPlaybackRate = rate;
    video.playbackRate = rate;
  }, [rate]);

  useEffect(() => {
    applyRate();
  }, [applyRate, hls, play]);

  const hold = useHold(play !== null && message === '', toggleRate, HOLD_ZONE_START);

  const togglePlay = () => {
    const video = videoRef.current;
    if (!video) return;
    if (video.paused) void video.play().catch(() => {});
    else video.pause();
  };

  const handleError = () => {
    if (!hls) setPlay((p) => ({ hls: true, growing: false, duration: p?.duration ?? null }));
  };

  if (!play) {
    return <p className="w-full text-center text-sm text-white/70">Loading…</p>;
  }

  return (
    <div className="flex h-full w-full flex-col">
      <div className="relative flex min-h-0 flex-1 items-center justify-center">
        <video
          key={`${file.id}:${hls ? 'hls' : 'direct'}`}
          ref={videoRef}
          src={hls ? undefined : `/api/files/media/${file.id}`}
          controls
          autoPlay
          playsInline
          preload="metadata"
          onError={handleError}
          onPlaying={() => {
            setMessage('');
            applyRate();
          }}
          onLoadedMetadata={applyRate}
          className="file-video max-h-full w-full"
        />
        <div
          className="absolute bottom-14 right-0 top-0 w-[38%] select-none [-webkit-touch-callout:none]"
          onClick={() => {
            if (!hold.consumeHold()) togglePlay();
          }}
          {...hold.handlers}
        />
        {pill && (
          <div
            key={pill.id}
            className="pointer-events-none absolute left-1/2 top-3 -translate-x-1/2 rounded-full bg-black/60 px-3 py-1 text-sm font-semibold tabular-nums text-white backdrop-blur-sm"
          >
            {pill.text}
          </div>
        )}
        {message && (
          <p className="pointer-events-none absolute inset-x-6 top-1/2 -translate-y-1/2 text-center text-sm text-white/80">
            {message}
          </p>
        )}
      </div>
      <ScrubBar
        videoRef={videoRef}
        showTimes
        knownDuration={play.duration}
        className="w-full shrink-0 px-3 pb-[max(0.5rem,env(safe-area-inset-bottom))]"
      />
    </div>
  );
}
