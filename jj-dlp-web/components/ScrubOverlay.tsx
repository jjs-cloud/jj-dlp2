import { ChevronsLeft, ChevronsRight } from 'lucide-react';

interface ScrubOverlayProps {
  total: number | null;
}

/** Pill showing the pending double-tap scrub total, placed on the side being tapped. */
export function ScrubOverlay({ total }: ScrubOverlayProps) {
  if (total === null) return null;
  const position = total > 0 ? 'right-[12%]' : total < 0 ? 'left-[12%]' : 'left-1/2 -translate-x-1/2';
  return (
    <div className={`pointer-events-none absolute top-1/2 -translate-y-1/2 ${position}`}>
      <div className="flex items-center gap-1 rounded-full bg-black/60 px-4 py-2 text-sm font-semibold tabular-nums text-white backdrop-blur-sm">
        {total < 0 && <ChevronsLeft className="h-5 w-5" />}
        <span>{`${total > 0 ? '+' : ''}${total}s`}</span>
        {total > 0 && <ChevronsRight className="h-5 w-5" />}
      </div>
    </div>
  );
}
