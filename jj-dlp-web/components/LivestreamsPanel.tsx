'use client';

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import { AlertTriangle, ChevronDown, ChevronUp, Plus, Trash2, X } from 'lucide-react';
import {
  ActionResponse,
  CHECK_PRIORITIES,
  LiveActionPayload,
  LiveSite,
  LiveStatusPayload,
  LiveStreamer,
} from '@/lib/jjdlp-types';
import { safeHttpUrl } from '@/lib/jjdlp-url';

interface LivestreamsPanelProps {
  pollSecs: number;
  onToast: (text: string, ok?: boolean) => void;
  onAuthError: () => void;
}

type PollOutcome = 'ok' | 'retry' | 'auth';

const pad2 = (n: number) => String(n).padStart(2, '0');

/** Formats seconds as `1h 05m 03s`, `5m 03s` or `3s`. */
function fmtDur(total: number): string {
  const secs = Math.max(0, Math.floor(total));
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs / 60) % 60);
  const s = secs % 60;
  if (h > 0) return `${h}h ${pad2(m)}m ${pad2(s)}s`;
  if (m > 0) return `${m}m ${pad2(s)}s`;
  return `${s}s`;
}

/** Formats an elapsed time as its largest whole unit, e.g. `5m ago`. */
function fmtAgo(total: number): string {
  const secs = Math.max(0, Math.floor(total));
  if (secs < 60) return '<1m ago';
  if (secs < 3600) return `${Math.floor(secs / 60)}m ago`;
  if (secs < 86400) return `${Math.floor(secs / 3600)}h ago`;
  return `${Math.floor(secs / 86400)}d ago`;
}

/** Formats a check interval as `30s`, `5m` or `1.5h`. */
function intervalShort(secs: number): string {
  if (secs < 60) return `${secs}s`;
  const [value, unit]: [number, string] = secs < 3600 ? [secs / 60, 'm'] : [secs / 3600, 'h'];
  return `${Math.round(value * 100) / 100}${unit}`;
}

function siteColor(color: string | null | undefined): string {
  return color && /^#[0-9a-fA-F]{6}$/.test(color) ? color : 'var(--jj-accent2)';
}

function nextCheckText(site: LiveSite, now: number): string {
  if (site.paused) return 'paused';
  if (!site.check) return 'waiting for first check';
  const left = Math.max(0, site.check.next_at - now);
  if (site.check.checking || left === 0) return 'checking…';
  return `next check in ${fmtDur(left)}`;
}

function skipText(s: LiveStreamer, now: number): string | null {
  if (!s.skipping) return null;
  if (s.skip_ends_at !== null && !s.live) {
    const left = Math.max(0, s.skip_ends_at - now);
    return `Enabling in ${pad2(Math.floor(left / 60))}:${pad2(left % 60)}`;
  }
  return 'Skipping current stream...';
}

/** Orders streamers by most recent live time, live ones first, keeping settings order for ties. */
function byLastLive(a: LiveStreamer, b: LiveStreamer): number {
  const rank = (s: LiveStreamer) => (s.live ? Infinity : (s.last_live ?? -1));
  const ra = rank(a);
  const rb = rank(b);
  if (ra === rb) return 0;
  return rb > ra ? 1 : -1;
}

function isValidLive(value: unknown): value is LiveStatusPayload {
  if (!value || typeof value !== 'object') return false;
  const v = value as Record<string, unknown>;
  return Array.isArray(v.sites) && Array.isArray(v.streamers);
}

function Chip({ label, color }: { label: string; color: string }) {
  return (
    <span
      className="rounded-full border px-2 py-0.5 text-[10px] font-semibold tracking-wide whitespace-nowrap"
      style={{ color, borderColor: `color-mix(in srgb, ${color} 45%, transparent)` }}
    >
      {label}
    </span>
  );
}

function UrlLine({ url, color }: { url: string; color: string }) {
  let head = '';
  let host = url;
  let tail = '';
  try {
    const u = new URL(url);
    head = `${u.protocol}//`;
    host = u.host;
    tail = `${u.pathname === '/' ? '' : u.pathname}${u.search}`;
  } catch {
    /* show the raw text */
  }
  const href = safeHttpUrl(url);
  const body = (
    <>
      <span>{head}</span>
      <span style={{ color }}>{host}</span>
      <span>{tail}</span>
    </>
  );
  return href ? (
    <a
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      className="truncate text-[var(--jj-muted)] hover:underline"
    >
      {body}
    </a>
  ) : (
    <span className="truncate text-[var(--jj-muted)]">{body}</span>
  );
}

interface StreamerRowProps {
  streamer: LiveStreamer;
  site: LiveSite | undefined;
  now: number;
  busy: boolean;
  onToggle: (s: LiveStreamer) => void;
  onPriority: (s: LiveStreamer) => void;
  onRemove: (s: LiveStreamer) => void;
}

function StreamerRow({ streamer: s, site, now, busy, onToggle, onPriority, onRemove }: StreamerRowProps) {
  const dotColor =
    s.live && !s.enabled
      ? 'var(--jj-muted)'
      : s.recording
        ? 'var(--jj-accent)'
        : s.live
          ? 'var(--jj-live)'
          : 'var(--jj-muted)';
  const liveFor = s.live && s.live_since !== null ? now - s.live_since : null;
  const skip = skipText(s, now);
  const hasWarn = s.restarts > 0 || s.interrupts > 0 || s.errors > 0;
  const borderClass =
    s.stalls > 0
      ? 'border-[var(--jj-danger)]/60'
      : hasWarn
        ? 'border-[var(--jj-warn)]/60'
        : 'border-[var(--jj-border)]';
  const intervalLabel = site ? intervalShort(site.intervals[s.priority]) : s.priority;

  return (
    <div className={`rounded-xl border bg-[var(--jj-bg)]/50 px-3 py-2.5 ${borderClass}`}>
      <div className="flex items-start gap-3">
        <span
          className={`mt-1.5 h-2.5 w-2.5 shrink-0 rounded-full ${s.live || s.recording ? 'animate-pulse' : ''}`}
          style={{ backgroundColor: dotColor }}
          aria-hidden="true"
        />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-baseline gap-x-3 gap-y-0.5">
            <span
              className={`max-w-full truncate text-[15px] font-medium ${
                s.enabled ? 'text-[var(--jj-text)]' : 'text-[var(--jj-muted)]'
              }`}
            >
              {s.name}
            </span>
            {s.resolution && <span className="text-xs text-[var(--jj-muted)]">{s.resolution}</span>}
            {liveFor !== null && (
              <span className="text-xs text-[var(--jj-muted)]">
                live for <span className="font-mono tabular-nums">{fmtDur(liveFor)}</span>
              </span>
            )}
            {skip && <span className="text-xs text-[var(--jj-warn)]">{skip}</span>}
          </div>
          <div className="mt-0.5 flex min-w-0 gap-1 text-xs">
            <UrlLine url={s.url} color={siteColor(site?.color)} />
            {s.last_live !== null && (
              <span className="shrink-0 text-[var(--jj-muted)]">· last live {fmtAgo(now - s.last_live)}</span>
            )}
          </div>
        </div>
      </div>

      <div className="mt-2 flex flex-wrap gap-1.5">
        {s.recording && s.enabled && <Chip label="RECORDING" color="var(--jj-accent)" />}
        {s.stalls > 0 && <Chip label={`STALLED ${s.stalls}×`} color="var(--jj-danger)" />}
        {s.live && <Chip label="LIVE" color="var(--jj-live)" />}
        {!s.live && !s.recording && <Chip label="OFFLINE" color="var(--jj-muted)" />}
        {s.checking_paused && <Chip label="PAUSED" color="var(--jj-warn)" />}
        {s.scheduled && <Chip label="SCHEDULED" color="var(--jj-muted)" />}
        {s.restarts > 0 && <Chip label={`RESTARTED ${s.restarts}×`} color="var(--jj-warn)" />}
        {s.interrupts > 0 && <Chip label={`INTERRUPT ${s.interrupts}×`} color="var(--jj-warn)" />}
        {s.errors > 0 && <Chip label={`ERROR ${s.errors}×`} color="var(--jj-warn)" />}
        {s.logging && <Chip label="LOGGING" color="var(--jj-muted)" />}
      </div>

      <div className="mt-2 flex items-center gap-2">
        <button
          type="button"
          role="switch"
          aria-checked={s.enabled}
          aria-label={`Record ${s.name}`}
          disabled={busy}
          onClick={() => onToggle(s)}
          className="flex min-h-[44px] items-center gap-2 pr-2 text-xs font-medium text-[var(--jj-text)] disabled:opacity-50"
        >
          <span
            className={`relative h-5 w-9 rounded-full transition-colors ${
              s.enabled ? 'bg-[var(--jj-live)]' : 'bg-[var(--jj-border)]'
            }`}
          >
            <span
              className={`absolute top-0.5 h-4 w-4 rounded-full bg-white transition-all ${
                s.enabled ? 'left-[1.125rem]' : 'left-0.5'
              }`}
            />
          </span>
          Record
        </button>

        <div className="ml-auto flex items-center gap-2">
          <button
            type="button"
            onClick={() => onPriority(s)}
            aria-label={`Check priority ${s.priority} for ${s.name}`}
            className={`min-h-[44px] min-w-[44px] rounded-lg border px-2.5 font-mono text-xs tabular-nums transition-colors hover:border-[var(--jj-accent)] ${
              s.waiting_on
                ? 'border-[var(--jj-warn)]/70 text-[var(--jj-warn)]'
                : 'border-[var(--jj-border)] text-[var(--jj-muted)]'
            }`}
          >
            {intervalLabel}
          </button>
          <button
            type="button"
            onClick={() => onRemove(s)}
            aria-label={`Remove ${s.name}`}
            className="flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-danger)]/50 px-3 text-xs font-medium text-[var(--jj-danger)] transition-colors hover:bg-[var(--jj-danger)]/10"
          >
            <Trash2 className="h-3.5 w-3.5" />
            Remove
          </button>
        </div>
      </div>

      {s.issue && (
        <p className="mt-2 flex items-start gap-1.5 text-xs text-[var(--jj-danger)]">
          <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span className="break-words">{s.issue}</span>
        </p>
      )}
    </div>
  );
}

export function LivestreamsPanel({ pollSecs, onToast, onAuthError }: LivestreamsPanelProps) {
  const [data, setData] = useState<LiveStatusPayload | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [now, setNow] = useState(() => Math.floor(Date.now() / 1000));
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [priorityFor, setPriorityFor] = useState<number | null>(null);
  const [confirmRemove, setConfirmRemove] = useState<{ id: number; name: string } | null>(null);
  const [addSiteId, setAddSiteId] = useState<string>('');
  const [addName, setAddName] = useState('');

  const offsetRef = useRef(0);
  const refetchTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const onToastRef = useRef(onToast);
  const onAuthErrorRef = useRef(onAuthError);
  const pollSecsRef = useRef(pollSecs);

  useEffect(() => {
    onToastRef.current = onToast;
    onAuthErrorRef.current = onAuthError;
    pollSecsRef.current = pollSecs;
  }, [onToast, onAuthError, pollSecs]);

  useEffect(() => {
    const tick = setInterval(() => setNow(Math.floor(Date.now() / 1000) + offsetRef.current), 1000);
    return () => clearInterval(tick);
  }, []);

  const fetchStatus = useCallback(async (): Promise<PollOutcome> => {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 5000);
    try {
      const res = await fetch('/api/live/status', {
        method: 'GET',
        cache: 'no-store',
        credentials: 'same-origin',
        signal: controller.signal,
      });
      if (res.status === 401) {
        setError('Authentication required — reload page to sign in');
        onAuthErrorRef.current();
        return 'auth';
      }
      const contentType = res.headers.get('content-type') || '';
      if (!res.ok || !contentType.includes('application/json')) {
        setError(
          res.status === 404
            ? 'Livestreams API not found — update jj-dlp on the host'
            : `Host returned HTTP ${res.status}`
        );
        return 'retry';
      }
      const json = (await res.json()) as unknown;
      if (!isValidLive(json)) {
        setError('Unexpected response from jj-dlp host');
        return 'retry';
      }
      offsetRef.current = json.generated_at - Math.floor(Date.now() / 1000);
      setNow(json.generated_at);
      setData(json);
      setError(null);
      return 'ok';
    } catch (err) {
      setError(
        err instanceof Error && err.name === 'AbortError'
          ? 'Timed out waiting for jj-dlp host'
          : 'Network request failed'
      );
      return 'retry';
    } finally {
      clearTimeout(timer);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | null = null;

    const loop = (delayMs: number) => {
      timer = setTimeout(async () => {
        if (cancelled) return;
        const outcome = await fetchStatus();
        if (cancelled || outcome === 'auth') return;
        loop(Math.max(2, pollSecsRef.current) * 1000);
      }, delayMs);
    };

    loop(0);

    return () => {
      cancelled = true;
      if (timer) clearTimeout(timer);
      if (refetchTimer.current) clearTimeout(refetchTimer.current);
    };
  }, [fetchStatus]);

  const runAction = useCallback(
    async (payload: LiveActionPayload, key: string): Promise<boolean> => {
      setBusyKey(key);
      try {
        const res = await fetch('/api/live/action', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          credentials: 'same-origin',
          body: JSON.stringify(payload),
        });
        const json = (await res.json().catch(() => ({}))) as ActionResponse;
        if (res.status === 401) {
          onAuthErrorRef.current();
          onToastRef.current('Session expired — reload page to sign in', false);
          return false;
        }
        if (!res.ok || !json.ok) {
          onToastRef.current(json.error || `Action failed (HTTP ${res.status})`, false);
          return false;
        }
        onToastRef.current(json.message || 'Done', true);
        await fetchStatus();
        if (refetchTimer.current) clearTimeout(refetchTimer.current);
        refetchTimer.current = setTimeout(() => void fetchStatus(), 700);
        return true;
      } catch {
        onToastRef.current('Failed to reach jj-dlp host', false);
        return false;
      } finally {
        setBusyKey(null);
      }
    },
    [fetchStatus]
  );

  const sites = useMemo(() => data?.sites ?? [], [data]);
  const streamers = useMemo(() => data?.streamers ?? [], [data]);
  const siteById = useMemo(() => new Map<number, LiveSite>(sites.map((s): [number, LiveSite] => [s.id, s])), [sites]);

  const { liveList, groups } = useMemo(() => {
    const sorted = [...streamers].sort(byLastLive);
    const rest = sorted.filter((s) => !s.live);
    return {
      liveList: sorted.filter((s) => s.live),
      groups: sites
        .map((site) => ({ site, list: rest.filter((s) => s.site_id === site.id) }))
        .filter((g) => g.list.length > 0),
    };
  }, [sites, streamers]);

  const addOptions = useMemo(() => sites.filter((s) => s.can_add), [sites]);
  const activeAddSite = addOptions.find((s) => String(s.id) === addSiteId) ?? addOptions[0];
  const recordingCount = useMemo(() => streamers.filter((s) => s.recording).length, [streamers]);

  const priorityStreamer = priorityFor === null ? undefined : streamers.find((s) => s.id === priorityFor);
  const prioritySite = priorityStreamer ? siteById.get(priorityStreamer.site_id) : undefined;

  const handleToggle = (s: LiveStreamer) =>
    void runAction({ action: s.enabled ? 'disable' : 'enable', streamer_id: s.id }, `streamer-${s.id}`);

  const handleAdd = async (e: React.FormEvent) => {
    e.preventDefault();
    const username = addName.trim();
    if (!activeAddSite || !username) return;
    const ok = await runAction({ action: 'add', site_id: activeAddSite.id, username }, 'add');
    if (ok) setAddName('');
  };

  const renderRow = (s: LiveStreamer) => (
    <StreamerRow
      key={s.id}
      streamer={s}
      site={siteById.get(s.site_id)}
      now={now}
      busy={busyKey === `streamer-${s.id}`}
      onToggle={handleToggle}
      onPriority={(st) => setPriorityFor(st.id)}
      onRemove={(st) => setConfirmRemove({ id: st.id, name: st.name })}
    />
  );

  const cardClass = 'space-y-2.5 rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-3.5 sm:p-4';

  return (
    <div className="mx-auto max-w-3xl space-y-4">
      {/* Add Streamer Form */}
      <form
        onSubmit={handleAdd}
        className="rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-3.5"
      >
        <p className="mb-2.5 text-xs font-medium text-[var(--jj-muted)]">Add Streamer</p>
        <div className="flex flex-col gap-2 sm:flex-row">
          <select
            aria-label="Site"
            value={activeAddSite ? String(activeAddSite.id) : ''}
            onChange={(e) => setAddSiteId(e.target.value)}
            className="min-h-[44px] rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/80 px-3 text-base text-[var(--jj-text)] focus:border-[var(--jj-accent)] focus:outline-none sm:w-44 sm:text-sm"
          >
            {addOptions.map((s) => (
              <option key={s.id} value={String(s.id)}>
                {s.name}
              </option>
            ))}
          </select>
          <input
            type="text"
            value={addName}
            onChange={(e) => setAddName(e.target.value)}
            placeholder="Username…"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            className="min-h-[44px] flex-1 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/80 px-3 text-base text-[var(--jj-text)] placeholder:text-[var(--jj-muted)]/60 focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
          />
          <button
            type="submit"
            disabled={!addName.trim() || !activeAddSite || busyKey === 'add'}
            className="flex min-h-[44px] shrink-0 items-center justify-center gap-1.5 rounded-lg bg-[var(--jj-accent)] px-4 text-sm font-semibold text-[#060913] transition-opacity hover:opacity-90 disabled:opacity-40 whitespace-nowrap"
          >
            <Plus className="h-4 w-4" />
            Add
          </button>
        </div>
      </form>

      {/* Summary + Clear warnings */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <p className="font-mono text-xs text-[var(--jj-muted)] tabular-nums">
          {liveList.length} live · {recordingCount} recording · {streamers.length} total
        </p>
        {data?.any_warning && (
          <button
            type="button"
            onClick={() => void runAction({ action: 'clear_warnings' }, 'clear_warnings')}
            disabled={busyKey === 'clear_warnings'}
            className="min-h-[40px] rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3.5 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] disabled:opacity-50"
          >
            Clear warnings
          </button>
        )}
      </div>

      {error && (
        <div className="flex items-start gap-2 rounded-xl border border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 px-4 py-2.5 text-xs font-medium text-[var(--jj-danger)]">
          <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span>{error}</span>
        </div>
      )}

      {data?.problems.map((p) => (
        <div
          key={p}
          className="flex items-start gap-2 rounded-xl border border-[var(--jj-warn)]/40 bg-[var(--jj-warn)]/10 px-4 py-2.5 text-xs font-medium text-[var(--jj-warn)]"
        >
          <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span className="break-words">{p}</span>
        </div>
      ))}

      {!data && !error && <p className="text-sm text-[var(--jj-muted)]">Loading livestreams…</p>}

      {data && streamers.length === 0 && (
        <p className="text-sm text-[var(--jj-muted)]">
          No streamers yet. Pick a site and add a username above.
        </p>
      )}

      {/* Live block */}
      {liveList.length > 0 && (
        <section className={cardClass}>
          <h2 className="font-display text-lg font-semibold text-[var(--jj-live)]">Live</h2>
          {liveList.map(renderRow)}
        </section>
      )}

      {/* Site blocks */}
      {groups.map(({ site, list }, i) => {
        const up = i > 0 ? groups[i - 1].site.id : null;
        const down = i < groups.length - 1 ? groups[i + 1].site.id : null;
        return (
          <section key={site.id} className={cardClass}>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
              <h2
                className="font-display max-w-full truncate text-lg font-semibold"
                style={{ color: siteColor(site.color) }}
              >
                {site.name}
              </h2>
              {site.logging && <Chip label="LOGGING" color="var(--jj-muted)" />}
              {site.paused && <Chip label="PAUSED" color="var(--jj-warn)" />}
              <span className="ml-auto flex items-center gap-1.5 text-xs text-[var(--jj-muted)]">
                {site.check && (
                  <span style={{ color: site.check.ok ? 'var(--jj-live)' : 'var(--jj-danger)' }}>
                    {site.check.ok ? '●' : '✕'}
                  </span>
                )}
                {nextCheckText(site, now)}
              </span>
              <span className="flex items-center gap-1">
                <button
                  type="button"
                  aria-label={`Move ${site.name} up`}
                  disabled={up === null || busyKey === 'swap'}
                  onClick={() => up !== null && void runAction({ action: 'swap_sites', a: site.id, b: up }, 'swap')}
                  className="flex h-9 w-9 items-center justify-center rounded-lg border border-[var(--jj-border)] text-[var(--jj-muted)] transition-colors hover:border-[var(--jj-accent)] disabled:opacity-30"
                >
                  <ChevronUp className="h-4 w-4" />
                </button>
                <button
                  type="button"
                  aria-label={`Move ${site.name} down`}
                  disabled={down === null || busyKey === 'swap'}
                  onClick={() =>
                    down !== null && void runAction({ action: 'swap_sites', a: site.id, b: down }, 'swap')
                  }
                  className="flex h-9 w-9 items-center justify-center rounded-lg border border-[var(--jj-border)] text-[var(--jj-muted)] transition-colors hover:border-[var(--jj-accent)] disabled:opacity-30"
                >
                  <ChevronDown className="h-4 w-4" />
                </button>
              </span>
            </div>
            {list.map(renderRow)}
          </section>
        );
      })}

      {/* Priority menu */}
      <AnimatePresence>
        {priorityStreamer && prioritySite && (
          <motion.div
            key="prio-bg"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.15 }}
            onClick={() => setPriorityFor(null)}
            className="fixed inset-0 z-50 flex items-end justify-center bg-black/70 backdrop-blur-sm sm:items-center sm:p-4"
          >
            <motion.div
              key="prio-menu"
              initial={{ opacity: 0, y: 20 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: 20 }}
              transition={{ duration: 0.16 }}
              onClick={(e) => e.stopPropagation()}
              className="w-full rounded-t-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-5 text-[var(--jj-text)] sm:max-w-sm sm:rounded-2xl"
            >
              <div className="flex items-center justify-between gap-3">
                <h3 className="truncate text-base font-semibold">{priorityStreamer.name} · Check priority</h3>
                <button
                  type="button"
                  aria-label="Close"
                  onClick={() => setPriorityFor(null)}
                  className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg text-[var(--jj-muted)] hover:bg-[var(--jj-surface-hi)] hover:text-[var(--jj-text)]"
                >
                  <X className="h-5 w-5" />
                </button>
              </div>
              {priorityStreamer.waiting_on && (
                <p className="mt-2 text-xs text-[var(--jj-danger)]">
                  warning: waiting on {priorityStreamer.waiting_on}
                </p>
              )}
              <div className="pb-safe mt-4 space-y-2">
                {CHECK_PRIORITIES.map((p) => {
                  const active = p === priorityStreamer.priority;
                  return (
                    <button
                      key={p}
                      type="button"
                      disabled={busyKey === `priority-${priorityStreamer.id}`}
                      onClick={async () => {
                        const id = priorityStreamer.id;
                        setPriorityFor(null);
                        if (!active) {
                          await runAction({ action: 'set_priority', streamer_id: id, priority: p }, `priority-${id}`);
                        }
                      }}
                      className={`min-h-[44px] w-full rounded-lg border px-4 text-left text-sm transition-colors disabled:opacity-50 ${
                        active
                          ? 'border-[var(--jj-accent)] bg-[var(--jj-accent)] font-semibold text-[#060913]'
                          : 'border-[var(--jj-border)] text-[var(--jj-text)] hover:border-[var(--jj-accent)]'
                      }`}
                    >
                      {p} (every {intervalShort(prioritySite.intervals[p])})
                    </button>
                  );
                })}
                <button
                  type="button"
                  onClick={async () => {
                    const id = priorityStreamer.id;
                    const paused = !priorityStreamer.pause_checking;
                    setPriorityFor(null);
                    await runAction({ action: 'set_pause_checking', streamer_id: id, paused }, `pause-${id}`);
                  }}
                  className="min-h-[44px] w-full rounded-lg border border-[var(--jj-border)] px-4 text-left text-sm text-[var(--jj-warn)] transition-colors hover:border-[var(--jj-warn)]"
                >
                  {priorityStreamer.pause_checking ? 'Resume checking' : 'Pause checking'}
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Remove confirmation */}
      <AnimatePresence>
        {confirmRemove && (
          <motion.div
            key="rm-bg"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.15 }}
            onClick={() => setConfirmRemove(null)}
            className="fixed inset-0 z-50 flex items-end justify-center bg-black/70 backdrop-blur-sm sm:items-center sm:p-4"
          >
            <motion.div
              key="rm-dialog"
              initial={{ opacity: 0, y: 16 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: 16 }}
              onClick={(e) => e.stopPropagation()}
              className="w-full rounded-t-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-5 sm:max-w-sm sm:rounded-2xl"
            >
              <h3 className="text-base font-semibold text-[var(--jj-text)]">Remove {confirmRemove.name}?</h3>
              <p className="mt-1.5 text-sm text-[var(--jj-muted)]">
                This stops monitoring {confirmRemove.name} and removes it from the list.
              </p>
              <div className="pb-safe mt-5 flex justify-end gap-2">
                <button
                  type="button"
                  onClick={() => setConfirmRemove(null)}
                  className="min-h-[44px] rounded-lg border border-[var(--jj-border)] px-4 text-xs font-medium text-[var(--jj-text)]"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const target = confirmRemove;
                    setConfirmRemove(null);
                    await runAction({ action: 'remove', streamer_id: target.id }, `streamer-${target.id}`);
                  }}
                  className="min-h-[44px] rounded-lg bg-[var(--jj-danger)] px-4 text-xs font-semibold text-white"
                >
                  Remove streamer
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
