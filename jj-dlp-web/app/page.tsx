'use client';

import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import {
  FileText,
  FolderOpen,
  Layers,
  Radio,
  Settings,
} from 'lucide-react';
import { AccountsPanel } from '@/components/AccountsPanel';
import { FilesPanel } from '@/components/FilesPanel';
import { LivestreamsPanel } from '@/components/LivestreamsPanel';
import { LogsPanel } from '@/components/LogsPanel';
import { PostsWorkspace } from '@/components/PostsWorkspace';
import { SettingsWebUiView } from '@/components/SettingsWebUiView';
import {
  applySkinAttribute,
  getConnectionSettingsSnapshot,
  getServerSettingsSnapshot,
  saveConnectionSettings,
  subscribeConnectionSettings,
} from '@/lib/jjdlp-storage';
import {
  ConnectionHealth,
  ConnectionSettings,
  PostSection,
  PostsActionPayload,
  PostsStatusPayload,
} from '@/lib/jjdlp-types';

type NavTab = 'livestreams' | 'posts' | 'accounts' | 'files' | 'logs' | 'settings';
type PollOutcome = 'connected' | 'retry' | 'auth_error';

const EMPTY_STATUS: PostsStatusPayload = {
  generated_at: 0,
  all_paused: false,
  sites: [],
  add_options: [],
  posts: [],
  notices: [],
  log: [],
};

function isValidPostsStatus(value: unknown): value is PostsStatusPayload {
  if (!value || typeof value !== 'object') return false;
  const v = value as Record<string, unknown>;
  return Array.isArray(v.sites) && Array.isArray(v.posts);
}

export default function HomePage() {
  const settings = useSyncExternalStore(
    subscribeConnectionSettings,
    getConnectionSettingsSnapshot,
    getServerSettingsSnapshot
  );
  const [activeTab, setActiveTab] = useState<NavTab>('livestreams');
  const [status, setStatus] = useState<PostsStatusPayload>(EMPTY_STATUS);
  const [health, setHealth] = useState<ConnectionHealth>('connecting');
  const [statusDetail, setStatusDetail] = useState('');
  const [toast, setToast] = useState<{ text: string; ok: boolean } | null>(null);
  const [section, setSection] = useState<PostSection>('unviewed');
  const [selectedAccount, setSelectedAccount] = useState<{ siteId: number; name: string } | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);

  const settingsRef = useRef(settings);
  const toastTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    settingsRef.current = settings;
    applySkinAttribute(settings.skin);
  }, [settings]);

  const showToast = useCallback((text: string, ok = true) => {
    setToast({ text, ok });
    if (toastTimer.current) clearTimeout(toastTimer.current);
    toastTimer.current = setTimeout(() => setToast(null), 4000);
  }, []);

  const fetchStatus = useCallback(async (): Promise<PollOutcome> => {
    setHealth((prev) => (prev === 'connected' ? 'connected' : 'connecting'));
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 5000);

    try {
      const res = await fetch('/api/posts/status', {
        method: 'GET',
        cache: 'no-store',
        credentials: 'same-origin',
        signal: controller.signal,
      });

      if (res.status === 401) {
        setHealth('auth_error');
        setStatusDetail('Authentication required — reload page to sign in');
        return 'auth_error';
      }

      const contentType = res.headers.get('content-type') || '';
      if (!res.ok || !contentType.includes('application/json')) {
        setHealth('unreachable');
        setStatusDetail(
          res.status === 404
            ? 'jj-dlp host API not found on this origin'
            : `Host returned HTTP ${res.status}`
        );
        return 'retry';
      }

      const data = (await res.json()) as unknown;
      if (!isValidPostsStatus(data)) {
        setHealth('unreachable');
        setStatusDetail('Unexpected response from jj-dlp host');
        return 'retry';
      }

      setStatus(data);
      setHealth('connected');
      setStatusDetail('');
      return 'connected';
    } catch (err) {
      setHealth('unreachable');
      setStatusDetail(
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
        if (cancelled) return;
        if (outcome === 'connected' || outcome === 'retry') {
          loop(settingsRef.current.pollSecs * 1000);
        }
      }, delayMs);
    };

    loop(0);

    return () => {
      cancelled = true;
      if (timer) clearTimeout(timer);
    };
  }, [settings.pollSecs, fetchStatus]);

  const handleSaveSettings = useCallback((next: ConnectionSettings) => {
    saveConnectionSettings(next);
    applySkinAttribute(next.skin);
  }, []);

  const handleAction = useCallback(
    async (payload: PostsActionPayload) => {
      setBusyKey(payload.action);
      try {
        const res = await fetch('/api/posts/action', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          credentials: 'same-origin',
          body: JSON.stringify(payload),
        });
        const json = (await res.json().catch(() => ({}))) as {
          ok?: boolean;
          message?: string;
          error?: string;
        };
        if (res.status === 401) {
          setHealth('auth_error');
          showToast('Session expired — reload page to sign in', false);
          return;
        }
        if (!res.ok || !json.ok) {
          showToast(json.error || `Action failed (HTTP ${res.status})`, false);
          return;
        }
        if (payload.action !== 'set_opened') showToast(json.message || 'Done', true);
        await fetchStatus();
      } catch {
        showToast('Failed to reach jj-dlp host', false);
      } finally {
        setBusyKey(null);
      }
    },
    [fetchStatus, showToast]
  );

  const unviewedTotal = useMemo(
    () => status.posts.filter((p) => p.state !== 'Removed' && !p.viewed).length,
    [status.posts]
  );

  const connectionLabel =
    health === 'connected'
      ? 'Connected'
      : health === 'auth_error'
        ? 'Auth required'
        : health === 'connecting'
          ? 'Connecting…'
          : 'Unreachable';

  const connectionColor =
    health === 'connected'
      ? 'var(--jj-live)'
      : health === 'auth_error' || health === 'connecting'
        ? 'var(--jj-warn)'
        : 'var(--jj-danger)';

  const handleLiveAuthError = useCallback(() => {
    setHealth('auth_error');
    setStatusDetail('Authentication required — reload page to sign in');
  }, []);

  const navItems: Array<{ key: NavTab; label: string; icon: typeof Layers; badge?: number }> = [
    { key: 'livestreams', label: 'Livestreams', icon: Radio },
    { key: 'posts', label: 'Posts', icon: Layers, badge: unviewedTotal },
    { key: 'files', label: 'Files', icon: FolderOpen },
    { key: 'logs', label: 'Log', icon: FileText },
    { key: 'settings', label: 'Settings', icon: Settings },
  ];

  const navActive: NavTab = activeTab === 'accounts' ? 'posts' : activeTab;
  const feedSection = activeTab === 'posts' || activeTab === 'accounts';

  return (
    <div className="flex min-h-dvh flex-col lg:flex-row">
      {/* Desktop Left Sidebar */}
      <aside className="hidden lg:sticky lg:top-0 lg:flex lg:h-dvh lg:w-60 lg:shrink-0 lg:flex-col lg:border-r lg:border-[var(--jj-border)] lg:bg-[var(--jj-surface)]/80 lg:p-4">
        <div className="px-2 py-1">
          <span className="font-display text-lg font-bold tracking-tight text-[var(--jj-text)]">
            jj-dlp
          </span>
        </div>

        <nav className="mt-6 flex-1 space-y-1.5" aria-label="Main navigation">
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = navActive === item.key;
            return (
              <button
                key={item.key}
                type="button"
                onClick={() => setActiveTab(item.key)}
                className={`flex min-h-[44px] w-full items-center justify-between rounded-xl px-3 text-sm font-medium transition-colors whitespace-nowrap ${
                  active
                    ? 'bg-[var(--jj-accent)] text-[#060913] font-semibold'
                    : 'text-[var(--jj-muted)] hover:bg-[var(--jj-surface-hi)] hover:text-[var(--jj-text)]'
                }`}
              >
                <span className="flex items-center gap-2.5">
                  <Icon className="h-4 w-4" />
                  {item.label}
                </span>
                {typeof item.badge === 'number' && item.badge > 0 && (
                  <span
                    className={`font-mono text-xs tabular-nums ${
                      active ? 'text-[#060913]/80' : 'text-[var(--jj-accent2)]'
                    }`}
                  >
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        <div className="border-t border-[var(--jj-border)] pt-3">
          <button
            type="button"
            onClick={() => setActiveTab('settings')}
            className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-xs transition-colors hover:bg-[var(--jj-surface-hi)]"
          >
            <span
              className="h-2 w-2 shrink-0 rounded-full"
              style={{ backgroundColor: connectionColor }}
              aria-hidden="true"
            />
            <span className="truncate font-mono text-[var(--jj-muted)]">{connectionLabel}</span>
          </button>
        </div>
      </aside>

      {/* Main Shell Column */}
      <div className="flex min-w-0 flex-1 flex-col pb-20 lg:pb-0">
        {/* Sticky Header: Feed/Accounts switch on those pages, page title elsewhere */}
        <header className="sticky top-0 z-30 border-b border-[var(--jj-border)] bg-[var(--jj-bg)]/90 backdrop-blur-md">
          <div className="mx-auto flex h-[52px] w-full max-w-7xl items-center px-4 lg:h-16 lg:px-8">
            {feedSection ? (
              <div
                className="mx-auto grid w-full max-w-2xl grid-cols-2 gap-2"
                role="group"
                aria-label="Feed or Accounts"
              >
                {(
                  [
                    { key: 'posts', label: 'Feed' },
                    { key: 'accounts', label: 'Accounts' },
                  ] as const
                ).map((item) => {
                  const active = activeTab === item.key;
                  return (
                    <button
                      key={item.key}
                      type="button"
                      aria-pressed={active}
                      onClick={() => setActiveTab(item.key)}
                      className={`min-h-[40px] rounded-lg border px-3 text-sm transition-colors whitespace-nowrap ${
                        active
                          ? 'border-[var(--jj-accent)] bg-[var(--jj-accent)] font-semibold text-[#060913]'
                          : 'border-[var(--jj-border)] bg-[var(--jj-surface)] font-medium text-[var(--jj-text)] hover:border-[var(--jj-accent)]'
                      }`}
                    >
                      {item.label}
                    </button>
                  );
                })}
              </div>
            ) : (
              <div className="flex min-w-0 items-center gap-3">
                <span className="font-display text-base font-bold text-[var(--jj-text)] whitespace-nowrap lg:hidden">
                  jj-dlp
                </span>
                <span className="hidden text-base font-semibold text-[var(--jj-text)] lg:inline">
                  {activeTab === 'livestreams'
                    ? 'Livestreams'
                    : activeTab === 'files'
                      ? 'Files'
                      : activeTab === 'logs'
                        ? 'Engine'
                        : 'Settings · Web UI'}
                </span>
                <span className="flex items-center gap-1.5 text-xs text-[var(--jj-muted)] lg:hidden">
                  <span
                    className="h-2 w-2 rounded-full"
                    style={{ backgroundColor: connectionColor }}
                    aria-hidden="true"
                  />
                  <span className="truncate">{health === 'connected' ? 'Live' : health}</span>
                </span>
              </div>
            )}
          </div>
        </header>

        {/* Inline Toast Banner */}
        <AnimatePresence>
          {toast && (
            <motion.div
              key="toast-banner"
              initial={{ opacity: 0, y: -8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -8 }}
              transition={{ duration: 0.15 }}
              className="mx-4 mt-3 lg:mx-8"
            >
              <div
                className={`rounded-xl border px-4 py-2.5 text-xs font-medium ${
                  toast.ok
                    ? 'border-[var(--jj-live)]/40 bg-[var(--jj-live)]/10 text-[var(--jj-live)]'
                    : 'border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 text-[var(--jj-danger)]'
                }`}
              >
                {toast.text}
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* Active Page Content */}
        <main className="mx-auto w-full max-w-7xl flex-1 p-4 lg:p-8">
          {activeTab === 'livestreams' && (
            <LivestreamsPanel
              pollSecs={settings.pollSecs}
              onToast={showToast}
              onAuthError={handleLiveAuthError}
            />
          )}

          {activeTab === 'posts' && (
            <div className="mx-auto max-w-2xl">
              <PostsWorkspace
                status={status}
                newestFirst={settings.newestFirst}
                onToggleSort={() =>
                  handleSaveSettings({ ...settings, newestFirst: !settings.newestFirst })
                }
                section={section}
                onSectionChange={setSection}
                selectedAccount={selectedAccount}
                onSelectAccount={setSelectedAccount}
                onAction={handleAction}
              />
            </div>
          )}

          {activeTab === 'accounts' && (
            <div className="mx-auto max-w-2xl">
              <AccountsPanel
                status={status}
                section={section}
                onSectionChange={setSection}
                selectedAccount={selectedAccount}
                onSelectAccount={(acc) => {
                  setSelectedAccount(acc);
                  setActiveTab('posts');
                }}
                onAction={handleAction}
                busyKey={busyKey}
              />
            </div>
          )}

          {activeTab === 'files' && <FilesPanel onAuthError={handleLiveAuthError} />}

          {activeTab === 'logs' && <LogsPanel lines={status.log} />}

          {activeTab === 'settings' && (
            <SettingsWebUiView
              settings={settings}
              health={health}
              statusDetail={statusDetail}
              onSaveSettings={handleSaveSettings}
              onTestConnection={async () => {
                const outcome = await fetchStatus();
                if (outcome === 'connected') {
                  showToast('Connected to jj-dlp host', true);
                } else if (outcome === 'auth_error') {
                  showToast('Sign-in required', false);
                } else {
                  showToast('jj-dlp host not reachable on this origin', false);
                }
              }}
            />
          )}
        </main>
      </div>

      {/* Mobile Fixed Bottom Navigation Bar (56px + safe area) */}
      <nav
        aria-label="Mobile navigation"
        className="pb-safe fixed bottom-0 left-0 right-0 z-40 grid h-16 grid-cols-5 border-t border-[var(--jj-border)] bg-[var(--jj-bg)]/95 backdrop-blur-md lg:hidden"
      >
        {navItems.map((item) => {
          const Icon = item.icon;
          const active = navActive === item.key;
          return (
            <button
              key={item.key}
              type="button"
              onClick={() => setActiveTab(item.key)}
              className={`relative flex min-h-[44px] flex-col items-center justify-center gap-0.5 transition-colors ${
                active ? 'text-[var(--jj-accent)]' : 'text-[var(--jj-muted)]'
              }`}
            >
              <div className="relative">
                <Icon className="h-5 w-5" />
                {typeof item.badge === 'number' && item.badge > 0 && (
                  <span className="absolute -right-2.5 -top-1 rounded-full bg-[var(--jj-accent)] px-1 font-mono text-[10px] font-bold text-[#060913] tabular-nums">
                    {item.badge > 99 ? '99+' : item.badge}
                  </span>
                )}
              </div>
              <span className="text-[11px] font-medium tracking-tight">{item.label}</span>
            </button>
          );
        })}
      </nav>
    </div>
  );
}
