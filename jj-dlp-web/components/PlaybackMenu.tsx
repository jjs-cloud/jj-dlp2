'use client';

import { useEffect, useRef, useState } from 'react';
import { Check, Ellipsis } from 'lucide-react';
import type { PlayInfo, PlaybackMethod } from '@/lib/jjdlp-hls';

interface PlaybackMenuProps {
  play: PlayInfo | null;
  method: PlaybackMethod;
  onMethodChange: (method: PlaybackMethod) => void;
  muted: boolean;
  onToggleMute: () => void;
  className?: string;
}

const METHODS: Array<{ value: PlaybackMethod; label: string }> = [
  { value: 'direct', label: 'Direct' },
  { value: 'hls-copy', label: 'HLS Copy' },
  { value: 'hls-encode', label: 'HLS Encode' },
];

const BUTTON_CLASS =
  'pointer-events-auto flex h-12 w-12 items-center justify-center rounded-full bg-black/45 text-white backdrop-blur-sm transition-colors hover:bg-black/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--jj-accent)]';

const ITEM_CLASS = 'flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-sm text-white/90 transition-colors hover:bg-white/10';

export function PlaybackMenu({ play, method, onMethodChange, muted, onToggleMute, className }: PlaybackMenuProps) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setOpen(false);
    };
    document.addEventListener('pointerdown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [open]);

  const media = play?.media ?? null;

  return (
    <div
      ref={rootRef}
      className={`pointer-events-auto ${className ?? ''}`}
      onClick={(event) => event.stopPropagation()}
      onPointerDown={(event) => event.stopPropagation()}
      onPointerUp={(event) => event.stopPropagation()}
    >
      <button
        type="button"
        onClick={() => setOpen((value) => !value)}
        aria-label="Playback options"
        aria-haspopup="menu"
        aria-expanded={open}
        className={BUTTON_CLASS}
      >
        <Ellipsis className="h-6 w-6" />
      </button>

      {open && (
        <div
          role="menu"
          className="absolute right-0 top-full z-50 mt-2 w-[min(18rem,calc(100vw-1.5rem))] overflow-hidden rounded-xl border border-white/10 bg-black/85 text-white shadow-xl backdrop-blur-md"
        >
          <div className="border-b border-white/10 px-3 py-2.5">
            <p className="text-[10px] font-semibold uppercase tracking-wider text-white/50">Media type</p>
            <p className="mt-0.5 text-sm font-medium leading-snug text-white/95">
              {media?.summary ?? 'Unknown media'}
            </p>
          </div>

          <div className="p-1">
            <button type="button" role="menuitemcheckbox" aria-checked={muted} onClick={onToggleMute} className={ITEM_CLASS}>
              <span className="flex h-4 w-4 shrink-0 items-center justify-center">
                {muted && <Check className="h-4 w-4 text-[var(--jj-accent)]" />}
              </span>
              <span>Mute</span>
            </button>
            <div className="my-1 border-t border-white/10" />
            {METHODS.map((option) => {
              const selected = method === option.value;
              return (
                <button
                  key={option.value}
                  type="button"
                  role="menuitemradio"
                  aria-checked={selected}
                  onClick={() => {
                    onMethodChange(option.value);
                    setOpen(false);
                  }}
                  className={ITEM_CLASS}
                >
                  <span className="flex h-4 w-4 shrink-0 items-center justify-center">
                    {selected && <Check className="h-4 w-4 text-[var(--jj-accent)]" />}
                  </span>
                  <span className={selected ? 'font-semibold text-white' : ''}>{option.label}</span>
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
