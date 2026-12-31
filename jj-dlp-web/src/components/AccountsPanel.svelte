<script module lang="ts">
  import { sessionSet } from '../lib/jjdlp-session.svelte';

  // Every site starts expanded in a new session.
  const collapsed = sessionSet<number>('jjdlp_web_collapsed_sites');
</script>

<script lang="ts">
  import AlertTriangle from '@lucide/svelte/icons/triangle-alert';
  import Minus from '@lucide/svelte/icons/minus';
  import Pause from '@lucide/svelte/icons/pause';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Search from '@lucide/svelte/icons/search';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import X from '@lucide/svelte/icons/x';
  import { CHECK_PRIORITIES } from '../lib/jjdlp-types';
  import type {
    AddSiteOption,
    CheckPriority,
    PostAccount,
    PostSection,
    PostSiteSummary,
    PostsActionPayload,
    PostsStatusPayload,
  } from '../lib/jjdlp-types';
  import { inSection } from '../lib/jjdlp-posts';
  import { secondClock } from '../lib/jjdlp-clock.svelte';
  import Modal from './Modal.svelte';
  import PostSectionTabs from './PostSectionTabs.svelte';

  interface Props {
    status: PostsStatusPayload;
    section: PostSection;
    onSectionChange: (section: PostSection) => void;
    selectedAccount: { siteId: number; name: string } | null;
    /** `search` is set when the account was listed for a post title, so Feed keeps the text. */
    onSelectAccount: (acc: { siteId: number; name: string } | null, search?: string) => void;
    onAction: (payload: PostsActionPayload) => Promise<void>;
    busyKey: string | null;
  }

  let { status, section, onSectionChange, selectedAccount, onSelectAccount, onAction, busyKey }: Props = $props();

  let selectedSiteKey = $state('');
  let newInput = $state('');
  let editing = $state.raw<{ site: PostSiteSummary; account: PostAccount } | null>(null);
  let draftPriority = $state<CheckPriority>('Normal');
  let draftTikwm = $state<'inherit' | 'on' | 'off'>('inherit');
  let confirmRemove = $state.raw<{ siteId: number; name: string } | null>(null);

  const optionValue = (o: AddSiteOption) => (o.kind === 'site' ? `site:${o.site_id}` : `preset:${o.preset}`);

  const addOptions = $derived(status.add_options);
  const activeAddOption = $derived<AddSiteOption | undefined>(
    addOptions.length ? (addOptions.find((o) => optionValue(o) === selectedSiteKey) ?? addOptions[0]) : undefined,
  );

  // Failed has no per-account list here, so it counts as Unviewed like the desktop app.
  const counted = $derived<PostSection>(section === 'viewed' || section === 'starred' ? section : 'unviewed');

  const countByAccount = $derived.by(() => {
    const map = new Map<string, number>();
    for (const p of status.posts) {
      if (inSection(p, counted)) {
        const k = `${p.site_id}:${p.account.toLowerCase()}`;
        map.set(k, (map.get(k) ?? 0) + 1);
      }
    }
    return map;
  });

  let search = $state('');
  const query = $derived(search.trim().toLowerCase());

  // Accounts with a post in this section whose title or account matches the search.
  const postHits = $derived.by(() => {
    const hits = new Set<string>();
    if (!query) return hits;
    for (const p of status.posts) {
      if (inSection(p, section) && (p.title.toLowerCase().includes(query) || p.account.toLowerCase().includes(query))) {
        hits.add(`${p.site_id}:${p.account.toLowerCase()}`);
      }
    }
    return hits;
  });

  const nameMatches = (name: string) => name.toLowerCase().includes(query);

  // While searching: the matching accounts and the selected one, without the sites left empty.
  const listedSites = $derived.by(() => {
    if (!query) return status.sites;
    return status.sites
      .map((site) => ({
        ...site,
        accounts: site.accounts.filter(
          (a) =>
            nameMatches(a.name) ||
            postHits.has(`${site.id}:${a.name.toLowerCase()}`) ||
            (selectedAccount?.siteId === site.id && selectedAccount.name.toLowerCase() === a.name.toLowerCase()),
        ),
      }))
      .filter((site) => site.accounts.length > 0);
  });

  const anyCollapsed = $derived(!query && status.sites.some((s) => collapsed.value.has(s.id)));
  const anyExpanded = $derived(!query && status.sites.some((s) => !collapsed.value.has(s.id)));

  function chooseAccount(siteId: number, name: string, isSelected: boolean) {
    const byTitle = query && !nameMatches(name) && postHits.has(`${siteId}:${name.toLowerCase()}`);
    onSelectAccount(isSelected ? null : { siteId, name }, byTitle ? search : undefined);
  }

  function toggleSite(id: number) {
    const next = new Set(collapsed.value);
    if (!next.delete(id)) next.add(id);
    collapsed.value = next;
  }

  const dismissedCount = $derived((status.dismissed ?? []).reduce((n, d) => n + d.count, 0));
  const totalCount = $derived(status.posts.filter((p) => inSection(p, counted)).length);

  function formatCountdown(nextAt: number | null, paused: boolean, checking: boolean, now: number): string {
    if (paused) return 'paused';
    if (checking) return 'checking…';
    if (!nextAt) return 'scheduled';
    const secs = Math.max(0, nextAt - now);
    if (secs >= 3600) return `${Math.floor(secs / 3600)}h`;
    if (secs >= 60) return `${Math.floor(secs / 60)}m`;
    return `${secs}s`;
  }

  async function handleAdd(e: SubmitEvent) {
    e.preventDefault();
    const option = activeAddOption;
    if (!option || !newInput.trim()) return;
    await onAction({
      action: 'add_account',
      site_id: option.kind === 'site' ? option.site_id : undefined,
      preset: option.kind === 'preset' ? option.preset : undefined,
      input: newInput.trim(),
    });
    newInput = '';
  }

  function openEditor(site: PostSiteSummary, account: PostAccount) {
    editing = { site, account };
    draftPriority = account.priority;
    draftTikwm = account.tikwm === null ? 'inherit' : account.tikwm ? 'on' : 'off';
  }

  async function saveEditor() {
    const cur = editing;
    if (!cur) return;
    await onAction({
      action: 'set_account_settings',
      site_id: cur.site.id,
      name: cur.account.name,
      priority: draftPriority,
      tikwm: draftTikwm === 'inherit' ? null : draftTikwm === 'on',
    });
    editing = null;
  }

  const fieldClass =
    'min-h-[44px] rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/80 px-3 text-base text-[var(--jj-text)] focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm';
  const globalBtn =
    'flex min-h-[44px] flex-1 items-center justify-center gap-2 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap';
</script>

<div class="space-y-4">
  <!-- Add Account Form -->
  <form onsubmit={handleAdd} class="rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-3.5">
    <p class="mb-2.5 text-xs font-medium text-[var(--jj-muted)]">Add Account</p>
    <div class="flex flex-col gap-2 sm:flex-row">
      <select
        aria-label="Site or preset"
        value={activeAddOption ? optionValue(activeAddOption) : ''}
        onchange={(e) => (selectedSiteKey = e.currentTarget.value)}
        class={[fieldClass, 'sm:w-44']}
      >
        {#each addOptions as opt (optionValue(opt))}
          <option value={optionValue(opt)}>{opt.name}</option>
        {/each}
      </select>
      <input
        type="text"
        bind:value={newInput}
        placeholder="Username or profile URL…"
        autocapitalize="none"
        autocorrect="off"
        spellcheck={false}
        class={[fieldClass, 'flex-1 placeholder:text-[var(--jj-muted)]/60']}
      />
      <button
        type="submit"
        disabled={!newInput.trim() || !activeAddOption || busyKey === 'add_account'}
        class="flex min-h-[44px] items-center justify-center gap-1.5 rounded-lg bg-[var(--jj-accent)] px-4 text-sm font-semibold text-[#060913] transition-opacity hover:opacity-90 disabled:opacity-40 whitespace-nowrap shrink-0"
      >
        <Plus class="h-4 w-4" />
        Add
      </button>
    </div>
  </form>

  <!-- Global Controls -->
  <div class="flex flex-wrap items-center gap-2">
    <button type="button" onclick={() => (collapsed.value = new Set())} disabled={!anyCollapsed} class={[globalBtn, 'disabled:opacity-50']}>
      Expand all
    </button>
    <button type="button" onclick={() => (collapsed.value = new Set(status.sites.map((s) => s.id)))} disabled={!anyExpanded} class={[globalBtn, 'disabled:opacity-50']}>
      Collapse all
    </button>
    <button type="button" onclick={() => onAction({ action: 'set_paused', paused: !status.all_paused })} class={globalBtn}>
      {#if status.all_paused}<Play class="h-4 w-4 text-[var(--jj-live)]" />{:else}<Pause class="h-4 w-4 text-[var(--jj-warn)]" />{/if}
      {status.all_paused ? 'Resume all' : 'Pause all'}
    </button>
  </div>

  <!-- Library section filter -->
  <PostSectionTabs posts={status.posts} {section} account={null} onChange={onSectionChange} {dismissedCount} />

  <!-- Account search -->
  <div class="relative">
    <Search class="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--jj-muted)]" />
    <input
      type="text"
      bind:value={search}
      placeholder="Search title or account…"
      aria-label="Search accounts"
      class="min-h-[44px] w-full rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] pl-9 {search ? 'pr-9' : 'pr-3'} text-base text-[var(--jj-text)] placeholder:text-[var(--jj-muted)]/60 focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
    />
    {#if search}
      <button
        type="button"
        onclick={() => (search = '')}
        aria-label="Clear search"
        class="absolute right-1 top-1/2 flex h-9 w-9 -translate-y-1/2 items-center justify-center rounded-md text-[var(--jj-muted)] hover:text-[var(--jj-text)]"
      >
        <X class="h-4 w-4" />
      </button>
    {/if}
  </div>

  <!-- All accounts filter row -->
  <div class="overflow-hidden rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)]">
    <button
      type="button"
      onclick={() => onSelectAccount(null)}
      class={[
        'flex min-h-[48px] w-full items-center justify-between px-3.5 text-left text-sm transition-colors',
        selectedAccount === null
          ? 'bg-[var(--jj-accent)]/15 font-semibold text-[var(--jj-text)]'
          : 'text-[var(--jj-text)] hover:bg-[var(--jj-surface-hi)]',
      ]}
    >
      <span>All accounts</span>
      <span class="font-mono text-xs text-[var(--jj-muted)] tabular-nums">{totalCount}</span>
    </button>

    {#each listedSites as site (site.id)}
      <div class="border-t border-[var(--jj-border)]">
        {const siteOpen = $derived(!!query || !collapsed.value.has(site.id))}
        {const hiddenError = $derived(!siteOpen && site.accounts.some((a) => a.error))}
        <button
          type="button"
          onclick={() => toggleSite(site.id)}
          disabled={!!query}
          aria-expanded={siteOpen}
          class="flex min-h-[44px] w-full items-center gap-2 bg-[var(--jj-bg)]/40 px-3.5 text-left text-xs text-[var(--jj-muted)] hover:bg-[var(--jj-surface-hi)]"
        >
          {#if siteOpen}<Minus class="h-4 w-4 shrink-0" />{:else}<Plus class="h-4 w-4 shrink-0" />{/if}
          {#if hiddenError}
            <AlertTriangle class="h-3.5 w-3.5 shrink-0 text-[var(--jj-danger)]" aria-label="An account has an error" />
          {/if}
          <span class="min-w-0 flex-1 truncate font-medium text-[var(--jj-text)]">{site.name}</span>
          <span class="font-mono tabular-nums">{formatCountdown(site.next_check_at, site.paused, site.checking, secondClock.now)}</span>
        </button>

        {#if !siteOpen}
          <!-- Collapsed: only the heading shows. -->
        {:else if site.accounts.length === 0}
          <p class="px-3.5 py-3 text-xs text-[var(--jj-muted)]">No accounts on {site.name}.</p>
        {:else}
          <div class="divide-y divide-[var(--jj-border)]/70">
            {#each site.accounts as acct (acct.name)}
              {const isSelected = $derived(
                selectedAccount?.siteId === site.id && selectedAccount.name.toLowerCase() === acct.name.toLowerCase()
              )}
              {const count = $derived(countByAccount.get(`${site.id}:${acct.name.toLowerCase()}`) ?? 0)}
              <div class="flex items-center gap-1 px-2 py-1.5">
                <button
                  type="button"
                  onclick={() => chooseAccount(site.id, acct.name, isSelected)}
                  class={[
                    'flex min-h-[44px] min-w-0 flex-1 items-center justify-between gap-2 rounded-lg px-2.5 text-left transition-colors',
                    isSelected ? 'bg-[var(--jj-accent)]/15 text-[var(--jj-text)]' : 'text-[var(--jj-text)] hover:bg-[var(--jj-surface-hi)]',
                  ]}
                >
                  <div class="min-w-0">
                    <div class="flex items-center gap-1.5">
                      <span class="truncate text-sm font-medium">@{acct.name}</span>
                      {#if !acct.enabled}<span class="text-xs text-[var(--jj-muted)]">(off)</span>{/if}
                    </div>
                    <div class="flex items-center gap-1.5 text-xs text-[var(--jj-muted)] tabular-nums">
                      <span>{acct.priority}</span>
                      {#if acct.checking}
                        <span aria-hidden="true">·</span>
                        <span class="text-[var(--jj-accent2)]">checking…</span>
                      {/if}
                      {#if acct.waiting_holder}
                        <span aria-hidden="true">·</span>
                        <span class="text-[var(--jj-warn)]">waiting</span>
                      {/if}
                      {#if acct.error}
                        <span aria-hidden="true">·</span>
                        <span class="inline-flex items-center gap-1 text-[var(--jj-danger)]">
                          <AlertTriangle class="h-3 w-3" />
                          error
                        </span>
                      {/if}
                    </div>
                  </div>
                  <span class="font-mono text-xs text-[var(--jj-accent2)] tabular-nums shrink-0">{count}</span>
                </button>

                <button
                  type="button"
                  onclick={() => onAction({ action: 'check_account', site_id: site.id, name: acct.name })}
                  disabled={!acct.enabled}
                  aria-label={`Check ${acct.name} now`}
                  class="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg text-[var(--jj-muted)] transition-colors hover:bg-[var(--jj-surface-hi)] hover:text-[var(--jj-text)] disabled:opacity-35"
                >
                  <RefreshCw class={['h-4 w-4', acct.checking && 'animate-spin text-[var(--jj-accent)]']} />
                </button>

                <button
                  type="button"
                  onclick={() => openEditor(site, acct)}
                  aria-label={`Settings for ${acct.name}`}
                  class="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg text-[var(--jj-muted)] transition-colors hover:bg-[var(--jj-surface-hi)] hover:text-[var(--jj-text)]"
                >
                  <SlidersHorizontal class="h-4 w-4" />
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/each}
  </div>

  <!-- Account Settings Bottom Sheet / Modal -->
  {#if editing}
    {const cur = $derived(editing)}
    <Modal onclose={() => (editing = null)} size="md" rise={20}>
      <div class="flex items-center justify-between gap-3">
        <div>
          <h3 class="text-base font-semibold">@{cur.account.name} Settings</h3>
          <p class="text-xs text-[var(--jj-muted)]">{cur.site.name}</p>
        </div>
        <button
          type="button"
          aria-label="Close"
          onclick={() => (editing = null)}
          class="flex h-11 w-11 items-center justify-center rounded-lg text-[var(--jj-muted)] hover:bg-[var(--jj-surface-hi)] hover:text-[var(--jj-text)]"
        >
          <X class="h-5 w-5" />
        </button>
      </div>

      {#if cur.account.error}
        <div class="mt-3 rounded-lg border border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 p-3 text-xs text-[var(--jj-danger)]">
          {cur.account.error}
        </div>
      {/if}

      <div class="mt-4 space-y-4">
        <label class="block space-y-1.5">
          <span class="text-xs font-medium text-[var(--jj-muted)]">Check frequency</span>
          <select bind:value={draftPriority} class={[fieldClass, 'w-full']}>
            {#each CHECK_PRIORITIES as p (p)}
              <option value={p}>{p} ({cur.site.intervals?.[p] ?? 900}s)</option>
            {/each}
          </select>
        </label>

        <label class="block space-y-1.5">
          <span class="text-xs font-medium text-[var(--jj-muted)]">Resolve TikTok videos with tikwm (HQ)</span>
          <select bind:value={draftTikwm} class={[fieldClass, 'w-full']}>
            <option value="inherit">Inherit ({cur.site.use_tikwm ? 'On' : 'Off'})</option>
            <option value="on">On</option>
            <option value="off">Off</option>
          </select>
        </label>
      </div>

      <div class="pb-safe mt-6 flex flex-wrap items-center justify-between gap-2">
        <button
          type="button"
          onclick={() => {
            confirmRemove = { siteId: cur.site.id, name: cur.account.name };
            editing = null;
          }}
          class="flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-danger)]/50 bg-[var(--jj-danger)]/10 px-3.5 text-xs font-medium text-[var(--jj-danger)] hover:bg-[var(--jj-danger)]/20"
        >
          <Trash2 class="h-4 w-4" />
          Remove
        </button>
        <div class="flex gap-2">
          <button
            type="button"
            onclick={() => (editing = null)}
            class="min-h-[44px] rounded-lg border border-[var(--jj-border)] px-4 text-xs font-medium text-[var(--jj-muted)] hover:text-[var(--jj-text)]"
          >
            Cancel
          </button>
          <button
            type="button"
            onclick={saveEditor}
            class="min-h-[44px] rounded-lg bg-[var(--jj-accent)] px-4 text-xs font-semibold text-[#060913] hover:opacity-90"
          >
            Save changes
          </button>
        </div>
      </div>
    </Modal>
  {/if}

  <!-- Confirm Remove Account Dialog -->
  {#if confirmRemove}
    {const target = $derived(confirmRemove)}
    <Modal onclose={() => (confirmRemove = null)}>
      <h3 class="text-base font-semibold text-[var(--jj-text)]">Remove @{target.name}?</h3>
      <p class="mt-1.5 text-sm text-[var(--jj-muted)]">
        This stops checking @{target.name} and removes its posts from the library.
      </p>
      <div class="pb-safe mt-5 flex justify-end gap-2">
        <button
          type="button"
          onclick={() => (confirmRemove = null)}
          class="min-h-[44px] rounded-lg border border-[var(--jj-border)] px-4 text-xs font-medium text-[var(--jj-text)]"
        >
          Cancel
        </button>
        <button
          type="button"
          onclick={async () => {
            // Read before closing: `target` follows `confirmRemove`, so it is null afterwards.
            const { siteId, name } = target;
            confirmRemove = null;
            if (selectedAccount?.siteId === siteId && selectedAccount.name.toLowerCase() === name.toLowerCase()) {
              onSelectAccount(null);
            }
            await onAction({ action: 'remove_account', site_id: siteId, name });
          }}
          class="min-h-[44px] rounded-lg bg-[var(--jj-danger)] px-4 text-xs font-semibold text-white"
        >
          Remove account
        </button>
      </div>
    </Modal>
  {/if}
</div>
