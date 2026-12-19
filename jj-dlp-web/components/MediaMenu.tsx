'use client';

import { useState } from 'react';
import { Check, Ellipsis } from 'lucide-react';
import type { Method } from '@/lib/jjdlp-hls';

interface MediaMenuProps {
  /** The kind of media in words; shown at the top of the menu. */
  label: string | null;
  muted: boolean;
  onToggleMute: () => void;
  /** Whether videos start playing automatically. Omit to hide the option. */
  autoplay?: boolean;
  onToggleAutoplay?: () => void;
  /** The method in use, or null while it is not known yet. */
  method: Method | null;
  canCopy: boolean;
  onChoose: (method: Method) => void;
  className?: string;
}

interface RowProps {
  text: string;
  checked: boolean;
  disabled?: boolean;
  onSelect: () => void;
}

function Row({ text, checked, disabled = false, onSelect }: RowProps) {
  return (
    <button
      type="button"
      role="menuitem"
      disabled={disabled}
      onClick={onSelect}
      className="flex w-full items-center justify-between px-4 py-2.5 text-left hover:bg-white/10 disabled:opacity-40"
    >
      <span>{text}</span>
      {checked && <Check className="h-4 w-4" />}
    </button>
  );
}

/** The ellipsis button and its menu: mute, autoplay when supported, the playback method, and what kind of media is playing. */
export function MediaMenu({ label, muted, onToggleMute, autoplay, onToggleAutoplay, method, canCopy, onChoose, className = '' }: MediaMenuProps) {
  const [open, setOpen] = useState(false);

  const pick = (next: Method) => {
    onChoose(next);
    setOpen(false);
  };

  return (
    <div
      className={`pointer-events-auto ${className}`}
      onPointerDown={(e) => e.stopPropagation()}
      onPointerUp={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
    >
      <button
        type="button"
        aria-label="Media options"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className="flex h-12 w-12 items-center justify-center rounded-full bg-black/40 text-white backdrop-blur-sm"
      >
        <Ellipsis className="h-6 w-6" />
      </button>
      {open && (
        <>
          <div className="fixed inset-0 z-40" onClick={() => setOpen(false)} />
          <div
            role="menu"
            className="absolute right-0 top-full z-50 mt-2 w-64 overflow-hidden rounded-xl bg-neutral-900/95 py-1 text-sm text-white shadow-xl backdrop-blur"
          >
            {label && <div className="break-words px-4 py-2 text-xs text-white/60">{label}</div>}
            <Row
              text="Mute"
              checked={muted}
              onSelect={() => {
                onToggleMute();
                setOpen(false);
              }}
            />
            {onToggleAutoplay && (
              <Row
                text="Autoplay"
                checked={autoplay === true}
                onSelect={() => {
                  onToggleAutoplay();
                  setOpen(false);
                }}
              />
            )}
            <div className="my-1 h-px bg-white/10" />
            <Row text="Direct" checked={method === 'direct'} disabled={method === null} onSelect={() => pick('direct')} />
            <Row text="HLS Copy" checked={method === 'copy'} disabled={method === null || !canCopy} onSelect={() => pick('copy')} />
            <Row text="HLS Encode" checked={method === 'encode'} disabled={method === null} onSelect={() => pick('encode')} />
          </div>
        </>
      )}
    </div>
  );
}
