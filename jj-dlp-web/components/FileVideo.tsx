'use client';

import { useCallback, useEffect, useRef, useState } from 'react';
import type { FileItem } from '@/lib/jjdlp-types';
import { useHlsVideo, usePlayMethod } from '@/lib/jjdlp-hls';
import { FAST_RATE, PILL_MS, useHold } from '@/lib/jjdlp-hold';
import { MediaMenu } from './MediaMenu';
import { ScrubBar } from './ScrubBar';
import { ScrubOverlay } from './ScrubOverlay';
import { useTapScrub } from '@/lib/jjdlp-scrub';

interface FileVideoProps {
  file: FileItem;
}

const HOLD_ZONE_START = 0.62;

export function FileVideo({ file }: FileVideoProps) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const { info, method, choose } = usePlayMethod('files', file.id, true);
  const [message, setMessage] = useState('');
  const [muted, setMuted] = useState(false);
  const [rate, setRate] = useState(1);
  const [pill, setPill] = useState<{ id: number; text: string } | null>(null);
  const rateRef = useRef(1);
  const pillSeq = useRef(0);
  const streamMethod = method === 'copy' || method === 'encode' ? method : null;

  useEffect(() => {
    setMessage('');
  }, [method]);

  useHlsVideo({ videoRef, enabled: streamMethod !== null, scope: 'files', id: file.id, method: streamMethod ?? 'copy', onMessage: setMessage });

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
  }, [applyRate, method]);

  const hold = useHold(method !== null && message === '', toggleRate, HOLD_ZONE_START);

  const scrub = useTapScrub(videoRef, true, () => {
    const video = videoRef.current;
    if (!video) return;
    if (video.paused) {
      void video.play().catch(() => {});
      return;
    }
    return () => {
      if (videoRef.current && !videoRef.current.paused) videoRef.current.pause();
    };
  });

  const handleError = () => {
    if (method === 'direct') setMessage("This browser can't play the file directly. Try HLS Copy or HLS Encode in the menu at the top right.");
  };

  if (!info || !method) {
    return <p className="w-full text-center text-sm text-white/70">Loading…</p>;
  }

  return (
    <div className="flex h-full w-full flex-col">
      <div className="relative flex min-h-0 flex-1 items-center justify-center">
        <video
          key={`${file.id}:${method}`}
          ref={videoRef}
          src={method === 'direct' ? `/api/files/media/${file.id}` : undefined}
          muted={muted}
          onVolumeChange={(e) => setMuted(e.currentTarget.muted)}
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
          className="absolute inset-x-0 bottom-14 top-0 touch-manipulation select-none [-webkit-touch-callout:none]"
          onClick={(e) => {
            if (!hold.consumeHold()) scrub.handleTap(e);
          }}
          {...hold.handlers}
        />
        <MediaMenu
          label={info.mediaLabel}
          muted={muted}
          onToggleMute={() => setMuted((m) => !m)}
          method={method}
          canCopy={info.canCopy}
          onChoose={choose}
          className="absolute right-3 top-3 z-30"
        />
        <ScrubOverlay total={scrub.total} />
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
        knownDuration={info.duration}
        className="w-full shrink-0 px-3 pb-[max(0.5rem,env(safe-area-inset-bottom))]"
      />
    </div>
  );
}
