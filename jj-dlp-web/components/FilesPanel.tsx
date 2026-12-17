'use client';

import { useCallback, useEffect, useMemo, useState } from 'react';
import { ChevronDown, ChevronRight, Play, RefreshCw, Wrench, X } from 'lucide-react';
import type { FileItem, FileJob, FilesListPayload } from '@/lib/jjdlp-types';

interface FilesPanelProps {
  onAuthError: () => void;
}

interface StreamerGroup {
  key: string;
  name: string;
  files: FileItem[];
}

interface SiteGroup {
  key: string;
  name: string;
  count: number;
  streamers: StreamerGroup[];
}

const OTHER = 'Other';
const JOB_POLL_MS = 2000;
const CONFIRM_MS = 4000;
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

function humanSize(bytes: number): string {
  let size = bytes;
  for (const unit of ['B', 'KB', 'MB', 'GB', 'TB']) {
    if (size < 1024) return unit === 'B' ? `${Math.floor(size)} B` : `${size.toFixed(1)} ${unit}`;
    size /= 1024;
  }
  return `${size.toFixed(1)} PB`;
}

function compareGroupNames(a: string, b: string): number {
  if (a === b) return 0;
  if (a === OTHER) return 1;
  if (b === OTHER) return -1;
  return collator.compare(a, b);
}

function groupFiles(files: FileItem[]): SiteGroup[] {
  const sites = new Map<string, Map<string, FileItem[]>>();
  for (const file of files) {
    const site = file.site || OTHER;
    const streamer = file.streamer || OTHER;
    let streamers = sites.get(site);
    if (!streamers) {
      streamers = new Map();
      sites.set(site, streamers);
    }
    const list = streamers.get(streamer);
    if (list) list.push(file);
    else streamers.set(streamer, [file]);
  }
  return [...sites.entries()]
    .sort(([a], [b]) => compareGroupNames(a, b))
    .map(([siteName, streamers]) => {
      const groups = [...streamers.entries()]
        .sort(([a], [b]) => compareGroupNames(a, b))
        .map(([name, list]) => ({
          key: `${siteName}\u0000${name}`,
          name,
          files: [...list].sort((a, b) => collator.compare(a.name, b.name)),
        }));
      return {
        key: siteName,
        name: siteName,
        count: groups.reduce((n, g) => n + g.files.length, 0),
        streamers: groups,
      };
    });
}

export function FilesPanel({ onAuthError }: FilesPanelProps) {
  const [files, setFiles] = useState<FileItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set());
  const [playing, setPlaying] = useState<FileItem | null>(null);
  const [jobs, setJobs] = useState<FileJob[]>([]);
  const [selected, setSelected] = useState<FileItem | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [actionError, setActionError] = useState('');

  const load = useCallback(async (silent = false) => {
    if (!silent) setLoading(true);
    try {
      const res = await fetch('/api/files/list', { cache: 'no-store', credentials: 'same-origin' });
      if (res.status === 401) {
        onAuthError();
        setError('Authentication required');
        return;
      }
      const data = (await res.json()) as FilesListPayload;
      if (!res.ok || !Array.isArray(data.files)) {
        setError(`Host returned HTTP ${res.status}`);
        return;
      }
      setFiles(data.files);
      setJobs(Array.isArray(data.jobs) ? data.jobs : []);
      setError('');
    } catch {
      setError('jj-dlp host not reachable');
    } finally {
      if (!silent) setLoading(false);
    }
  }, [onAuthError]);

  useEffect(() => {
    void load();
  }, [load]);

  const anyRunning = jobs.some((job) => job.state === 'running');

  useEffect(() => {
    if (!anyRunning) return;
    const timer = setInterval(() => void load(true), JOB_POLL_MS);
    return () => clearInterval(timer);
  }, [anyRunning, load]);

  useEffect(() => {
    if (!confirming) return;
    const timer = setTimeout(() => setConfirming(false), CONFIRM_MS);
    return () => clearTimeout(timer);
  }, [confirming]);

  const post = async (body: Record<string, string>) => {
    setActionError('');
    try {
      const res = await fetch('/api/files/action', {
        method: 'POST',
        credentials: 'same-origin',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      });
      if (res.status === 401) {
        onAuthError();
        return;
      }
      const data = (await res.json()) as { ok?: boolean; error?: string };
      if (!res.ok || !data.ok) setActionError(data.error || `Host returned HTTP ${res.status}`);
    } catch {
      setActionError('jj-dlp host not reachable');
    }
    void load(true);
  };

  const closeSheet = () => {
    setSelected(null);
    setConfirming(false);
  };

  const playSelected = () => {
    if (selected) setPlaying(selected);
    closeSheet();
  };

  const fixupSelected = () => {
    if (!selected) return;
    if (!confirming) {
      setConfirming(true);
      return;
    }
    const id = selected.id;
    closeSheet();
    void post({ action: 'fixup', id });
  };

  const groups = useMemo(() => groupFiles(files), [files]);

  const toggle = (key: string) => {
    setCollapsed((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  return (
    <div className="flex h-full flex-col gap-4">
      <div className="flex items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-semibold text-[var(--jj-text)]">Files</h2>
          <p className="text-xs text-[var(--jj-muted)] tabular-nums">
            {files.length} {files.length === 1 ? 'file' : 'files'}
          </p>
        </div>
        <button
          type="button"
          onClick={() => void load()}
          disabled={loading}
          className="flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] disabled:opacity-60"
        >
          <RefreshCw className={`h-4 w-4 ${loading ? 'animate-spin' : ''}`} />
          <span>Refresh</span>
        </button>
      </div>

      {actionError && (
        <p className="rounded-xl border border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 px-4 py-3 text-sm text-[var(--jj-danger)]">
          {actionError}
        </p>
      )}

      {jobs.length > 0 && (
        <div className="space-y-2 rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] px-4 py-3 text-sm">
          {jobs.map((job, idx) => (
            <div key={`${idx}-${job.name}`} className="flex items-center gap-3">
              <p
                className={`min-w-0 flex-1 break-words ${
                  job.state === 'failed'
                    ? 'text-[var(--jj-danger)]'
                    : job.state === 'done'
                      ? 'text-[var(--jj-live)]'
                      : job.state === 'cancelled'
                        ? 'text-[var(--jj-muted)]'
                        : 'text-[var(--jj-text)]'
                }`}
              >
                {job.state === 'running' ? `Fixing ${job.name}…` : job.message}
              </p>
              {job.state === 'running' && (
                <button
                  type="button"
                  onClick={() => void post({ action: 'cancel' })}
                  className="min-h-[36px] shrink-0 rounded-md border border-[var(--jj-danger)]/50 px-3 text-xs font-medium text-[var(--jj-danger)] hover:bg-[var(--jj-danger)]/10"
                >
                  Cancel
                </button>
              )}
            </div>
          ))}
        </div>
      )}

      {error && (
        <p className="rounded-xl border border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 px-4 py-3 text-sm text-[var(--jj-danger)]">
          {error}
        </p>
      )}

      {!error && !loading && files.length === 0 && (
        <p className="rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] px-4 py-6 text-center text-sm text-[var(--jj-muted)]">
          No files found.
        </p>
      )}

      <div className="space-y-3">
        {groups.map((site) => {
          const siteOpen = !collapsed.has(site.key);
          return (
            <section
              key={site.key}
              className="overflow-hidden rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)]"
            >
              <button
                type="button"
                onClick={() => toggle(site.key)}
                aria-expanded={siteOpen}
                className="flex min-h-[48px] w-full items-center gap-2 px-3 text-left text-sm font-semibold text-[var(--jj-text)] hover:bg-[var(--jj-surface-hi)]"
              >
                {siteOpen ? <ChevronDown className="h-4 w-4 shrink-0" /> : <ChevronRight className="h-4 w-4 shrink-0" />}
                <span className="min-w-0 flex-1 truncate">{site.name}</span>
                <span className="font-mono text-xs font-normal text-[var(--jj-muted)] tabular-nums">{site.count}</span>
              </button>

              {siteOpen &&
                site.streamers.map((streamer) => {
                  const open = !collapsed.has(streamer.key);
                  return (
                    <div key={streamer.key} className="border-t border-[var(--jj-border)]">
                      <button
                        type="button"
                        onClick={() => toggle(streamer.key)}
                        aria-expanded={open}
                        className="flex min-h-[44px] w-full items-center gap-2 pl-6 pr-3 text-left text-sm font-medium text-[var(--jj-accent)] hover:bg-[var(--jj-surface-hi)]"
                      >
                        {open ? <ChevronDown className="h-4 w-4 shrink-0" /> : <ChevronRight className="h-4 w-4 shrink-0" />}
                        <span className="min-w-0 flex-1 truncate">{streamer.name}</span>
                        <span className="font-mono text-xs font-normal text-[var(--jj-muted)] tabular-nums">
                          {streamer.files.length}
                        </span>
                      </button>

                      {open &&
                        streamer.files.map((file) => (
                          <button
                            key={file.id}
                            type="button"
                            onClick={() => setSelected(file)}
                            className="flex min-h-[44px] w-full items-center gap-2.5 py-2 pl-12 pr-3 text-left text-sm text-[var(--jj-text)] hover:bg-[var(--jj-surface-hi)]"
                          >
                            <Play className="h-3.5 w-3.5 shrink-0 text-[var(--jj-muted)]" />
                            <span className="min-w-0 flex-1 break-words">{file.name}</span>
                            <span className="shrink-0 font-mono text-xs text-[var(--jj-muted)] tabular-nums">
                              {humanSize(file.size)}
                            </span>
                          </button>
                        ))}
                    </div>
                  );
                })}
            </section>
          );
        })}
      </div>

      {selected && (
        <div className="fixed inset-0 z-40 flex flex-col justify-end bg-black/60" onClick={closeSheet}>
          <div
            className="space-y-3 rounded-t-2xl border-t border-[var(--jj-border)] bg-[var(--jj-surface)] px-4 pt-4 pb-[max(1rem,env(safe-area-inset-bottom))]"
            onClick={(e) => e.stopPropagation()}
          >
            <p className="break-words text-sm font-medium text-[var(--jj-text)]">{selected.name}</p>
            <button
              type="button"
              onClick={playSelected}
              className="flex min-h-[48px] w-full items-center justify-center gap-2 rounded-xl bg-[var(--jj-accent)] text-sm font-semibold text-[var(--jj-bg)]"
            >
              <Play className="h-4 w-4" />
              Play
            </button>
            <button
              type="button"
              onClick={fixupSelected}
              disabled={selected.fixing || anyRunning}
              className={`flex min-h-[48px] w-full items-center justify-center gap-2 rounded-xl border text-sm font-semibold transition-colors disabled:opacity-50 ${
                confirming
                  ? 'border-[var(--jj-warn)] bg-[var(--jj-warn)]/15 text-[var(--jj-warn)]'
                  : 'border-[var(--jj-border)] text-[var(--jj-text)]'
              }`}
            >
              <Wrench className="h-4 w-4" />
              {selected.fixing ? 'Fixing…' : anyRunning ? 'Fixup running' : confirming ? 'Tap again to Fixup' : 'Fixup'}
            </button>
            <button
              type="button"
              onClick={closeSheet}
              className="min-h-[44px] w-full rounded-xl text-sm text-[var(--jj-muted)]"
            >
              Close
            </button>
          </div>
        </div>
      )}

      {playing && (
        <div className="fixed inset-0 z-50 flex flex-col bg-black">
          <div className="flex items-center gap-3 px-3 py-2 pt-[max(0.5rem,env(safe-area-inset-top))]">
            <span className="min-w-0 flex-1 truncate text-sm text-white/90">{playing.name}</span>
            <button
              type="button"
              onClick={() => setPlaying(null)}
              aria-label="Close player"
              className="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-white/10 text-white hover:bg-white/20"
            >
              <X className="h-5 w-5" />
            </button>
          </div>
          <div className="flex min-h-0 flex-1 items-center justify-center">
            <video
              key={playing.id}
              src={`/api/files/media/${playing.id}`}
              controls
              autoPlay
              preload="metadata"
              className="max-h-full w-full"
            />
          </div>
        </div>
      )}
    </div>
  );
}
