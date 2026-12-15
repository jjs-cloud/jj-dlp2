'use client';

import { useEffect, useMemo, useRef, useState } from 'react';
import { ArrowDownToLine, Check, Copy, Search, X } from 'lucide-react';

interface LogsPanelProps {
  lines: string[];
}

export function LogsPanel({ lines }: LogsPanelProps) {
  const [query, setQuery] = useState('');
  const [pinned, setPinned] = useState(true);
  const [copied, setCopied] = useState(false);
  const boxRef = useRef<HTMLDivElement | null>(null);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return lines;
    return lines.filter((line) => line.toLowerCase().includes(q));
  }, [lines, query]);

  useEffect(() => {
    const el = boxRef.current;
    if (!el || !pinned) return;
    el.scrollTop = el.scrollHeight;
  }, [filtered, pinned]);

  const handleScroll = () => {
    const el = boxRef.current;
    if (!el) return;
    const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight <= 16;
    if (atBottom !== pinned) {
      setPinned(atBottom);
    }
  };

  const copyAll = async () => {
    try {
      await navigator.clipboard.writeText(filtered.join('\n'));
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // Ignore clipboard failures in insecure contexts
    }
  };

  return (
    <div className="flex h-full flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-semibold text-[var(--jj-text)]">Engine Log</h2>
          <p className="text-xs text-[var(--jj-muted)] tabular-nums">
            Showing {filtered.length} of {lines.length} recent lines
          </p>
        </div>

        <div className="flex w-full items-center gap-2 sm:w-auto">
          <div className="relative flex-1 sm:w-64">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--jj-muted)]" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filter log lines…"
              className="min-h-[44px] w-full rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] pl-9 pr-9 text-base text-[var(--jj-text)] placeholder:text-[var(--jj-muted)]/60 focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
            />
            {query && (
              <button
                type="button"
                onClick={() => setQuery('')}
                aria-label="Clear filter"
                className="absolute right-1 top-1/2 flex h-9 w-9 -translate-y-1/2 items-center justify-center rounded-md text-[var(--jj-muted)] hover:text-[var(--jj-text)]"
              >
                <X className="h-4 w-4" />
              </button>
            )}
          </div>

          <button
            type="button"
            onClick={() => {
              setPinned(true);
              if (boxRef.current) {
                boxRef.current.scrollTop = boxRef.current.scrollHeight;
              }
            }}
            className={`flex min-h-[44px] items-center gap-1.5 rounded-lg border px-3 text-xs font-medium transition-colors whitespace-nowrap ${
              pinned
                ? 'border-[var(--jj-accent)] bg-[var(--jj-accent)]/15 text-[var(--jj-accent)]'
                : 'border-[var(--jj-border)] bg-[var(--jj-surface)] text-[var(--jj-text)]'
            }`}
          >
            <ArrowDownToLine className="h-4 w-4" />
            <span className="hidden sm:inline">{pinned ? 'Auto-scroll' : 'Jump latest'}</span>
          </button>

          <button
            type="button"
            onClick={copyAll}
            className="flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
          >
            {copied ? <Check className="h-4 w-4 text-[var(--jj-live)]" /> : <Copy className="h-4 w-4" />}
            <span className="hidden sm:inline">{copied ? 'Copied' : 'Copy'}</span>
          </button>
        </div>
      </div>

      <div
        ref={boxRef}
        onScroll={handleScroll}
        className="min-h-[360px] flex-1 overflow-y-auto rounded-xl border border-[var(--jj-border)] bg-[var(--jj-bg)]/80 p-4 font-mono text-xs leading-6 text-[var(--jj-text)]/90"
      >
        {filtered.length === 0 ? (
          <p className="text-[var(--jj-muted)]">No log lines match your filter.</p>
        ) : (
          <div className="space-y-1">
            {filtered.map((line, idx) => {
              const lower = line.toLowerCase();
              const tone = lower.includes('error') || lower.includes('failed')
                ? 'text-[var(--jj-danger)]'
                : lower.includes('warn')
                  ? 'text-[var(--jj-warn)]'
                  : lower.includes('saved') || lower.includes('listening')
                    ? 'text-[var(--jj-live)]'
                    : 'text-[var(--jj-text)]/90';
              return (
                <div key={`${idx}-${line.slice(0, 24)}`} className={`break-words ${tone}`}>
                  {line}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
