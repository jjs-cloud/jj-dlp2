'use client';

import { useMemo, useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import {
  AlertTriangle,
  Pause,
  Play,
  Plus,
  RefreshCw,
  SlidersHorizontal,
  Trash2,
  X,
} from 'lucide-react';
import {
  AddSiteOption,
  CHECK_PRIORITIES,
  CheckPriority,
  PostAccount,
  PostItem,
  PostSection,
  PostSiteSummary,
  PostsActionPayload,
  PostsStatusPayload,
} from '@/lib/jjdlp-types';
import { inSection } from '@/lib/jjdlp-posts';
import { PostSectionTabs } from './PostSectionTabs';

interface AccountsPanelProps {
  status: PostsStatusPayload;
  section: PostSection;
  onSectionChange: (section: PostSection) => void;
  selectedAccount: { siteId: number; name: string } | null;
  onSelectAccount: (acc: { siteId: number; name: string } | null) => void;
  onAction: (payload: PostsActionPayload) => Promise<void>;
  busyKey: string | null;
}

function formatCountdown(nextAt: number | null, paused: boolean, checking: boolean): string {
  if (paused) return 'paused';
  if (checking) return 'checking…';
  if (!nextAt) return 'scheduled';
  const secs = Math.max(0, nextAt - Math.floor(Date.now() / 1000));
  if (secs >= 3600) return `${Math.floor(secs / 3600)}h`;
  if (secs >= 60) return `${Math.floor(secs / 60)}m`;
  return `${secs}s`;
}

export function AccountsPanel({
  status,
  section,
  onSectionChange,
  selectedAccount,
  onSelectAccount,
  onAction,
  busyKey,
}: AccountsPanelProps) {
  const [selectedSiteKey, setSelectedSiteKey] = useState<string>('');
  const [newInput, setNewInput] = useState('');
  const [editing, setEditing] = useState<{ site: PostSiteSummary; account: PostAccount } | null>(null);
  const [draftPriority, setDraftPriority] = useState<CheckPriority>('Normal');
  const [draftTikwm, setDraftTikwm] = useState<'inherit' | 'on' | 'off'>('inherit');
  const [confirmRemove, setConfirmRemove] = useState<{ siteId: number; name: string } | null>(null);

  const addOptions = status.add_options;
  const activeAddOption: AddSiteOption | undefined = useMemo(() => {
    if (!addOptions.length) return undefined;
    return (
      addOptions.find((o) =>
        o.kind === 'site' ? `site:${o.site_id}` === selectedSiteKey : `preset:${o.preset}` === selectedSiteKey
      ) ?? addOptions[0]
    );
  }, [addOptions, selectedSiteKey]);

  // Failed has no per-account list here, so it counts as Unviewed like the desktop app.
  const counted: PostSection = section === 'viewed' || section === 'starred' ? section : 'unviewed';

  const countByAccount = useMemo(() => {
    const map = new Map<string, number>();
    for (const p of status.posts) {
      if (inSection(p, counted)) {
        const k = `${p.site_id}:${p.account.toLowerCase()}`;
        map.set(k, (map.get(k) ?? 0) + 1);
      }
    }
    return map;
  }, [status.posts, counted]);

  const totalCount = useMemo(
    () => status.posts.filter((p) => inSection(p, counted)).length,
    [status.posts, counted]
  );

  const handleAdd = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeAddOption || !newInput.trim()) return;
    await onAction({
      action: 'add_account',
      site_id: activeAddOption.kind === 'site' ? activeAddOption.site_id : undefined,
      preset: activeAddOption.kind === 'preset' ? activeAddOption.preset : undefined,
      input: newInput.trim(),
    });
    setNewInput('');
  };

  const openEditor = (site: PostSiteSummary, account: PostAccount) => {
    setEditing({ site, account });
    setDraftPriority(account.priority);
    setDraftTikwm(account.tikwm === null ? 'inherit' : account.tikwm ? 'on' : 'off');
  };

  const saveEditor = async () => {
    if (!editing) return;
    await onAction({
      action: 'set_account_settings',
      site_id: editing.site.id,
      name: editing.account.name,
      priority: draftPriority,
      tikwm: draftTikwm === 'inherit' ? null : draftTikwm === 'on',
    });
    setEditing(null);
  };

  return (
    <div className="space-y-4">
      {/* Add Account Form */}
      <form
        onSubmit={handleAdd}
        className="rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-3.5"
      >
        <p className="mb-2.5 text-xs font-medium text-[var(--jj-muted)]">Add Account</p>
        <div className="flex flex-col gap-2 sm:flex-row">
          <select
            aria-label="Site or preset"
            value={
              activeAddOption
                ? activeAddOption.kind === 'site'
                  ? `site:${activeAddOption.site_id}`
                  : `preset:${activeAddOption.preset}`
                : ''
            }
            onChange={(e) => setSelectedSiteKey(e.target.value)}
            className="min-h-[44px] rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/80 px-3 text-base text-[var(--jj-text)] focus:border-[var(--jj-accent)] focus:outline-none sm:w-44 sm:text-sm"
          >
            {addOptions.map((opt) => {
              const val = opt.kind === 'site' ? `site:${opt.site_id}` : `preset:${opt.preset}`;
              return (
                <option key={val} value={val}>
                  {opt.name}
                </option>
              );
            })}
          </select>
          <input
            type="text"
            value={newInput}
            onChange={(e) => setNewInput(e.target.value)}
            placeholder="Username or profile URL…"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            className="min-h-[44px] flex-1 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/80 px-3 text-base text-[var(--jj-text)] placeholder:text-[var(--jj-muted)]/60 focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
          />
          <button
            type="submit"
            disabled={!newInput.trim() || !activeAddOption || busyKey === 'add_account'}
            className="flex min-h-[44px] items-center justify-center gap-1.5 rounded-lg bg-[var(--jj-accent)] px-4 text-sm font-semibold text-[#060913] transition-opacity hover:opacity-90 disabled:opacity-40 whitespace-nowrap shrink-0"
          >
            <Plus className="h-4 w-4" />
            Add
          </button>
        </div>
      </form>

      {/* Global Controls */}
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={() => onAction({ action: 'check_now' })}
          disabled={busyKey === 'check_now'}
          className="flex min-h-[44px] flex-1 items-center justify-center gap-2 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] disabled:opacity-50 whitespace-nowrap"
        >
          <RefreshCw className={`h-4 w-4 ${busyKey === 'check_now' ? 'animate-spin' : ''}`} />
          Check all now
        </button>
        <button
          type="button"
          onClick={() => onAction({ action: 'set_paused', paused: !status.all_paused })}
          className="flex min-h-[44px] flex-1 items-center justify-center gap-2 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
        >
          {status.all_paused ? <Play className="h-4 w-4 text-[var(--jj-live)]" /> : <Pause className="h-4 w-4 text-[var(--jj-warn)]" />}
          {status.all_paused ? 'Resume all' : 'Pause all'}
        </button>
      </div>

      {/* Library section filter */}
      <PostSectionTabs posts={status.posts} section={section} account={null} onChange={onSectionChange} />

      {/* All accounts filter row */}
      <div className="overflow-hidden rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)]">
        <button
          type="button"
          onClick={() => onSelectAccount(null)}
          className={`flex min-h-[48px] w-full items-center justify-between px-3.5 text-left text-sm transition-colors ${
            selectedAccount === null
              ? 'bg-[var(--jj-accent)]/15 font-semibold text-[var(--jj-text)]'
              : 'text-[var(--jj-text)] hover:bg-[var(--jj-surface-hi)]'
          }`}
        >
          <span>All accounts</span>
          <span className="font-mono text-xs text-[var(--jj-muted)] tabular-nums">{totalCount}</span>
        </button>

        {status.sites.map((site) => (
          <div key={site.id} className="border-t border-[var(--jj-border)]">
            <div className="flex items-center justify-between bg-[var(--jj-bg)]/40 px-3.5 py-2 text-xs text-[var(--jj-muted)]">
              <span className="font-medium text-[var(--jj-text)]">{site.name}</span>
              <span className="font-mono tabular-nums">
                {formatCountdown(site.next_check_at, site.paused, site.checking)}
              </span>
            </div>

            {site.accounts.length === 0 ? (
              <p className="px-3.5 py-3 text-xs text-[var(--jj-muted)]">No accounts on {site.name}.</p>
            ) : (
              <div className="divide-y divide-[var(--jj-border)]/70">
                {site.accounts.map((acct) => {
                  const isSelected =
                    selectedAccount?.siteId === site.id &&
                    selectedAccount.name.toLowerCase() === acct.name.toLowerCase();
                  const count = countByAccount.get(`${site.id}:${acct.name.toLowerCase()}`) ?? 0;

                  return (
                    <div key={acct.name} className="flex items-center gap-1 px-2 py-1.5">
                      <button
                        type="button"
                        onClick={() => onSelectAccount(isSelected ? null : { siteId: site.id, name: acct.name })}
                        className={`flex min-h-[44px] min-w-0 flex-1 items-center justify-between gap-2 rounded-lg px-2.5 text-left transition-colors ${
                          isSelected
                            ? 'bg-[var(--jj-accent)]/15 text-[var(--jj-text)]'
                            : 'text-[var(--jj-text)] hover:bg-[var(--jj-surface-hi)]'
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="flex items-center gap-1.5">
                            <span className="truncate text-sm font-medium">@{acct.name}</span>
                            {!acct.enabled && <span className="text-xs text-[var(--jj-muted)]">(off)</span>}
                          </div>
                          <div className="flex items-center gap-1.5 text-xs text-[var(--jj-muted)] tabular-nums">
                            <span>{acct.priority}</span>
                            {acct.checking && (
                              <>
                                <span aria-hidden="true">·</span>
                                <span className="text-[var(--jj-accent2)]">checking…</span>
                              </>
                            )}
                            {acct.waiting_holder && (
                              <>
                                <span aria-hidden="true">·</span>
                                <span className="text-[var(--jj-warn)]">waiting</span>
                              </>
                            )}
                            {acct.error && (
                              <>
                                <span aria-hidden="true">·</span>
                                <span className="inline-flex items-center gap-1 text-[var(--jj-danger)]">
                                  <AlertTriangle className="h-3 w-3" />
                                  error
                                </span>
                              </>
                            )}
                          </div>
                        </div>
                        <span className="font-mono text-xs text-[var(--jj-accent2)] tabular-nums shrink-0">
                          {count}
                        </span>
                      </button>

                      <button
                        type="button"
                        onClick={() => onAction({ action: 'check_account', site_id: site.id, name: acct.name })}
                        disabled={!acct.enabled}
                        aria-label={`Check ${acct.name} now`}
                        className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg text-[var(--jj-muted)] transition-colors hover:bg-[var(--jj-surface-hi)] hover:text-[var(--jj-text)] disabled:opacity-35"
                      >
                        <RefreshCw className={`h-4 w-4 ${acct.checking ? 'animate-spin text-[var(--jj-accent)]' : ''}`} />
                      </button>

                      <button
                        type="button"
                        onClick={() => openEditor(site, acct)}
                        aria-label={`Settings for ${acct.name}`}
                        className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg text-[var(--jj-muted)] transition-colors hover:bg-[var(--jj-surface-hi)] hover:text-[var(--jj-text)]"
                      >
                        <SlidersHorizontal className="h-4 w-4" />
                      </button>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        ))}
      </div>

      {/* Account Settings Bottom Sheet / Modal */}
      <AnimatePresence>
        {editing && (
          <motion.div
            key="acct-modal-bg"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.15 }}
            onClick={() => setEditing(null)}
            className="fixed inset-0 z-50 flex items-end justify-center bg-black/70 backdrop-blur-sm sm:items-center sm:p-4"
          >
            <motion.div
              key="acct-modal"
              initial={{ opacity: 0, y: 20 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: 20 }}
              transition={{ duration: 0.16 }}
              onClick={(e) => e.stopPropagation()}
              className="w-full rounded-t-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-5 text-[var(--jj-text)] sm:max-w-md sm:rounded-2xl"
            >
              <div className="flex items-center justify-between gap-3">
                <div>
                  <h3 className="text-base font-semibold">@{editing.account.name} Settings</h3>
                  <p className="text-xs text-[var(--jj-muted)]">{editing.site.name}</p>
                </div>
                <button
                  type="button"
                  onClick={() => setEditing(null)}
                  className="flex h-11 w-11 items-center justify-center rounded-lg text-[var(--jj-muted)] hover:bg-[var(--jj-surface-hi)] hover:text-[var(--jj-text)]"
                >
                  <X className="h-5 w-5" />
                </button>
              </div>

              {editing.account.error && (
                <div className="mt-3 rounded-lg border border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 p-3 text-xs text-[var(--jj-danger)]">
                  {editing.account.error}
                </div>
              )}

              <div className="mt-4 space-y-4">
                <label className="block space-y-1.5">
                  <span className="text-xs font-medium text-[var(--jj-muted)]">Check priority</span>
                  <select
                    value={draftPriority}
                    onChange={(e) => setDraftPriority(e.target.value as CheckPriority)}
                    className="min-h-[44px] w-full rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/80 px-3 text-base text-[var(--jj-text)] focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
                  >
                    {CHECK_PRIORITIES.map((p) => (
                      <option key={p} value={p}>
                        {p} ({editing.site.intervals?.[p] ?? 900}s)
                      </option>
                    ))}
                  </select>
                </label>

                <label className="block space-y-1.5">
                  <span className="text-xs font-medium text-[var(--jj-muted)]">
                    Resolve TikTok videos with tikwm (HQ)
                  </span>
                  <select
                    value={draftTikwm}
                    onChange={(e) => setDraftTikwm(e.target.value as 'inherit' | 'on' | 'off')}
                    className="min-h-[44px] w-full rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/80 px-3 text-base text-[var(--jj-text)] focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
                  >
                    <option value="inherit">Inherit ({editing.site.use_tikwm ? 'On' : 'Off'})</option>
                    <option value="on">On</option>
                    <option value="off">Off</option>
                  </select>
                </label>
              </div>

              <div className="pb-safe mt-6 flex flex-wrap items-center justify-between gap-2">
                <button
                  type="button"
                  onClick={() => {
                    setConfirmRemove({ siteId: editing.site.id, name: editing.account.name });
                    setEditing(null);
                  }}
                  className="flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-danger)]/50 bg-[var(--jj-danger)]/10 px-3.5 text-xs font-medium text-[var(--jj-danger)] hover:bg-[var(--jj-danger)]/20"
                >
                  <Trash2 className="h-4 w-4" />
                  Remove
                </button>
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => setEditing(null)}
                    className="min-h-[44px] rounded-lg border border-[var(--jj-border)] px-4 text-xs font-medium text-[var(--jj-muted)] hover:text-[var(--jj-text)]"
                  >
                    Cancel
                  </button>
                  <button
                    type="button"
                    onClick={saveEditor}
                    className="min-h-[44px] rounded-lg bg-[var(--jj-accent)] px-4 text-xs font-semibold text-[#060913] hover:opacity-90"
                  >
                    Save changes
                  </button>
                </div>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Confirm Remove Account Dialog */}
      <AnimatePresence>
        {confirmRemove && (
          <motion.div
            key="confirm-rm-acct-bg"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setConfirmRemove(null)}
            className="fixed inset-0 z-50 flex items-end justify-center bg-black/70 backdrop-blur-sm sm:items-center sm:p-4"
          >
            <motion.div
              key="confirm-rm-acct"
              initial={{ opacity: 0, y: 16 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: 16 }}
              onClick={(e) => e.stopPropagation()}
              className="w-full rounded-t-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-5 sm:max-w-sm sm:rounded-2xl"
            >
              <h3 className="text-base font-semibold text-[var(--jj-text)]">Remove @{confirmRemove.name}?</h3>
              <p className="mt-1.5 text-sm text-[var(--jj-muted)]">
                This stops checking @{confirmRemove.name} and removes its posts from the library.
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
                    if (
                      selectedAccount?.siteId === target.siteId &&
                      selectedAccount.name.toLowerCase() === target.name.toLowerCase()
                    ) {
                      onSelectAccount(null);
                    }
                    await onAction({ action: 'remove_account', site_id: target.siteId, name: target.name });
                  }}
                  className="min-h-[44px] rounded-lg bg-[var(--jj-danger)] px-4 text-xs font-semibold text-white"
                >
                  Remove account
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
