'use client';

import { useState, useSyncExternalStore } from 'react';
import { Check, Copy, LogIn, RefreshCw, Wifi } from 'lucide-react';
import {
  ConnectionHealth,
  ConnectionSettings,
  THEME_LABELS,
  ThemeKind,
} from '@/lib/jjdlp-types';

interface SettingsWebUiViewProps {
  settings: ConnectionSettings;
  health: ConnectionHealth;
  statusDetail: string;
  onSaveSettings: (next: ConnectionSettings) => void;
  onTestConnection: () => Promise<void>;
}

function subscribeOrigin() {
  return () => {};
}

export function SettingsWebUiView({
  settings,
  health,
  statusDetail,
  onSaveSettings,
  onTestConnection,
}: SettingsWebUiViewProps) {
  const [copied, setCopied] = useState(false);
  const [testing, setTesting] = useState(false);

  const hostOrigin = useSyncExternalStore(
    subscribeOrigin,
    () => window.location.origin,
    () => ''
  );

  const statusMeta = (() => {
    switch (health) {
      case 'connected':
        return { color: 'var(--jj-live)', label: 'Connected to jj-dlp host' };
      case 'connecting':
        return { color: 'var(--jj-accent2)', label: 'Connecting to jj-dlp host…' };
      case 'auth_error':
        return {
          color: 'var(--jj-warn)',
          label: statusDetail || 'Sign-in required (reload page to authenticate)',
        };
      case 'unreachable':
        return { color: 'var(--jj-danger)', label: statusDetail || 'Could not reach jj-dlp host' };
    }
  })();

  const handleCopyAddress = async () => {
    if (!hostOrigin) return;
    try {
      await navigator.clipboard.writeText(hostOrigin);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // Ignore clipboard failure
    }
  };

  const handleCheckHost = async () => {
    setTesting(true);
    try {
      await onTestConnection();
    } finally {
      setTesting(false);
    }
  };

  return (
    <div className="mx-auto max-w-3xl space-y-6">
      {/* Connection card */}
      <section className="rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-5 sm:p-6">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <h2 className="text-base font-semibold tracking-wide text-[var(--jj-text)]">jj-dlp</h2>
            <p className="mt-1 text-xs font-medium text-[var(--jj-warn)]">
              The Web UI is intended to be used on your local network only.
            </p>
          </div>
          <Wifi className="h-5 w-5 text-[var(--jj-accent)]" />
        </div>

        <p className="mt-2.5 text-sm text-[var(--jj-muted)]">
          Served directly by jj-dlp on your PC over Wi-Fi. Authentication uses the browser sign-in prompt and session cookie managed by jj-dlp.
        </p>

        {/* Live Status Row */}
        <div className="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--jj-border)]/80 bg-[var(--jj-bg)]/45 px-4 py-3">
          <div className="flex min-w-0 items-center gap-2.5 text-sm">
            <span
              className="h-2.5 w-2.5 shrink-0 rounded-full"
              style={{ backgroundColor: statusMeta.color }}
              aria-hidden="true"
            />
            <span className="truncate" style={{ color: statusMeta.color }}>
              {statusMeta.label}
            </span>
          </div>

          <div className="flex items-center gap-2">
            {health === 'auth_error' && (
              <button
                type="button"
                onClick={() => window.location.reload()}
                className="flex min-h-[38px] items-center gap-1.5 rounded-lg bg-[var(--jj-warn)] px-3 text-xs font-semibold text-[#060913] whitespace-nowrap"
              >
                <LogIn className="h-3.5 w-3.5" />
                Sign in
              </button>
            )}
            <button
              type="button"
              onClick={handleCheckHost}
              disabled={testing}
              className="flex min-h-[38px] items-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] disabled:opacity-40 whitespace-nowrap"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${testing ? 'animate-spin' : ''}`} />
              Check host
            </button>
          </div>
        </div>

        {/* Address + Copy Row */}
        {hostOrigin && (
          <div className="mt-4 flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-3">
            <span className="w-28 shrink-0 text-xs font-medium text-[var(--jj-muted)]">Address</span>
            <div className="flex min-w-0 flex-1 items-center justify-between gap-2 rounded-lg border border-[var(--jj-border)]/80 bg-[var(--jj-bg)]/50 px-3 py-2">
              <span className="truncate font-mono text-sm text-[var(--jj-accent2)] tabular-nums">
                {hostOrigin}
              </span>
              <button
                type="button"
                onClick={handleCopyAddress}
                className="flex min-h-[36px] shrink-0 items-center gap-1.5 rounded-md border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] hover:border-[var(--jj-accent)]"
              >
                {copied ? <Check className="h-3.5 w-3.5 text-[var(--jj-live)]" /> : <Copy className="h-3.5 w-3.5" />}
                {copied ? 'Copied' : 'Copy'}
              </button>
            </div>
          </div>
        )}

        {/* Refresh Rate */}
        <div className="mt-4 flex flex-col gap-1.5 sm:flex-row sm:items-center sm:gap-3">
          <label htmlFor="jj-poll" className="w-28 shrink-0 text-xs font-medium text-[var(--jj-muted)]">
            Refresh Rate
          </label>
          <select
            id="jj-poll"
            value={String(settings.pollSecs)}
            onChange={(e) => onSaveSettings({ ...settings, pollSecs: Number(e.target.value) || 5 })}
            className="min-h-[44px] w-40 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/70 px-3 text-base text-[var(--jj-text)] focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
          >
            <option value="3">Every 3s</option>
            <option value="5">Every 5s</option>
            <option value="10">Every 10s</option>
            <option value="15">Every 15s</option>
          </select>
        </div>
      </section>

      {/* Theme & Display Preferences */}
      <section className="rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-5 sm:p-6">
        <h2 className="text-base font-semibold text-[var(--jj-text)]">Appearance</h2>
        <p className="mt-1 text-sm text-[var(--jj-muted)]">
          Match your jj-dlp desktop theme across phone and browser sessions.
        </p>

        <div className="mt-4 grid grid-cols-2 gap-2.5 sm:grid-cols-4">
          {(Object.keys(THEME_LABELS) as ThemeKind[]).map((skin) => {
            const active = settings.skin === skin;
            return (
              <button
                key={skin}
                type="button"
                onClick={() => onSaveSettings({ ...settings, skin })}
                className={`min-h-[48px] rounded-xl border px-3 py-2 text-left text-xs font-medium transition-colors ${
                  active
                    ? 'border-[var(--jj-accent)] bg-[var(--jj-accent)]/15 text-[var(--jj-text)]'
                    : 'border-[var(--jj-border)] bg-[var(--jj-bg)]/40 text-[var(--jj-muted)] hover:text-[var(--jj-text)]'
                }`}
              >
                {THEME_LABELS[skin]}
              </button>
            );
          })}
        </div>
      </section>
    </div>
  );
}
