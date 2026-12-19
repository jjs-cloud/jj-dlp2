import type { LiveSite, LiveStatusPayload, LiveStreamer } from './jjdlp-types';

export const pad2 = (n: number) => String(n).padStart(2, '0');

/** Formats seconds as `1h 05m 03s`, `5m 03s` or `3s`. */
export function fmtDur(total: number): string {
  const secs = Math.max(0, Math.floor(total));
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs / 60) % 60);
  const s = secs % 60;
  if (h > 0) return `${h}h ${pad2(m)}m ${pad2(s)}s`;
  if (m > 0) return `${m}m ${pad2(s)}s`;
  return `${s}s`;
}

/** Formats an elapsed time as its largest whole unit, e.g. `5m ago`. */
export function fmtAgo(total: number): string {
  const secs = Math.max(0, Math.floor(total));
  if (secs < 60) return '<1m ago';
  if (secs < 3600) return `${Math.floor(secs / 60)}m ago`;
  if (secs < 86400) return `${Math.floor(secs / 3600)}h ago`;
  return `${Math.floor(secs / 86400)}d ago`;
}

/** Formats a check interval as `30s`, `5m` or `1.5h`. */
export function intervalShort(secs: number): string {
  if (secs < 60) return `${secs}s`;
  const [value, unit]: [number, string] = secs < 3600 ? [secs / 60, 'm'] : [secs / 3600, 'h'];
  return `${Math.round(value * 100) / 100}${unit}`;
}

export function siteColor(color: string | null | undefined): string {
  return color && /^#[0-9a-fA-F]{6}$/.test(color) ? color : 'var(--jj-accent2)';
}

export function nextCheckText(site: LiveSite, now: number): string {
  if (site.paused) return 'paused';
  if (!site.check) return 'waiting for first check';
  const left = Math.max(0, site.check.next_at - now);
  if (site.check.checking || left === 0) return 'checking…';
  return `next check in ${fmtDur(left)}`;
}

/** Orders streamers by most recent live time, live ones first, keeping settings order for ties. */
export function byLastLive(a: LiveStreamer, b: LiveStreamer): number {
  const rank = (s: LiveStreamer) => (s.live ? Infinity : (s.last_live ?? -1));
  const ra = rank(a);
  const rb = rank(b);
  if (ra === rb) return 0;
  return rb > ra ? 1 : -1;
}

export function isValidLive(value: unknown): value is LiveStatusPayload {
  if (!value || typeof value !== 'object') return false;
  const v = value as Record<string, unknown>;
  return Array.isArray(v.sites) && Array.isArray(v.streamers);
}
