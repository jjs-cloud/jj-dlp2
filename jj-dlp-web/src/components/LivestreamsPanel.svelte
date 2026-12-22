<script lang="ts">
  import { onMount } from 'svelte';
  import AlertTriangle from '@lucide/svelte/icons/triangle-alert';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ChevronUp from '@lucide/svelte/icons/chevron-up';
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import { CHECK_PRIORITIES } from '../lib/jjdlp-types';
  import type { ActionResponse, LiveActionPayload, LiveSite, LiveStatusPayload, LiveStreamer } from '../lib/jjdlp-types';
  import { byLastLive, intervalShort, isValidLive, nextCheckText, siteColor } from '../lib/jjdlp-live';
  import { share } from '../lib/jjdlp-share';
  import Chip from './Chip.svelte';
  import Modal from './Modal.svelte';
  import StreamerRow from './StreamerRow.svelte';

  interface Props {
    pollSecs: number;
    onToast: (text: string, ok?: boolean) => void;
    onAuthError: () => void;
  }

  let { pollSecs, onToast, onAuthError }: Props = $props();

  type PollOutcome = 'ok' | 'retry' | 'auth';

  let data = $state.raw<LiveStatusPayload | null>(null);
  let error = $state<string | null>(null);
  let now = $state(Math.floor(Date.now() / 1000));
  let busyKey = $state<string | null>(null);
  let priorityFor = $state<number | null>(null);
  let confirmRemove = $state.raw<{ id: number; name: string } | null>(null);
  let addSiteId = $state('');
  let addName = $state('');

  let offset = 0;
  let refetchTimer: ReturnType<typeof setTimeout> | null = null;

  // Keeps the countdowns moving between polls.
  onMount(() => {
    const tick = setInterval(() => (now = Math.floor(Date.now() / 1000) + offset), 1000);
    return () => clearInterval(tick);
  });

  async function fetchStatus(): Promise<PollOutcome> {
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
        error = 'Authentication required — reload page to sign in';
        onAuthError();
        return 'auth';
      }
      const contentType = res.headers.get('content-type') || '';
      if (!res.ok || !contentType.includes('application/json')) {
        error = res.status === 404 ? 'Livestreams API not found — update jj-dlp on the host' : `Host returned HTTP ${res.status}`;
        return 'retry';
      }
      const json = (await res.json()) as unknown;
      if (!isValidLive(json)) {
        error = 'Unexpected response from jj-dlp host';
        return 'retry';
      }
      offset = json.generated_at - Math.floor(Date.now() / 1000);
      now = json.generated_at;
      data = share(data, json);
      error = null;
      return 'ok';
    } catch (err) {
      error = err instanceof Error && err.name === 'AbortError' ? 'Timed out waiting for jj-dlp host' : 'Network request failed';
      return 'retry';
    } finally {
      clearTimeout(timer);
    }
  }

  onMount(() => {
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | null = null;

    const loop = (delayMs: number) => {
      timer = setTimeout(async () => {
        if (cancelled) return;
        const outcome = await fetchStatus();
        if (cancelled || outcome === 'auth') return;
        loop(Math.max(2, pollSecs) * 1000);
      }, delayMs);
    };

    loop(0);

    return () => {
      cancelled = true;
      if (timer) clearTimeout(timer);
      if (refetchTimer) clearTimeout(refetchTimer);
    };
  });

  async function runAction(payload: LiveActionPayload, key: string): Promise<boolean> {
    busyKey = key;
    try {
      const res = await fetch('/api/live/action', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        credentials: 'same-origin',
        body: JSON.stringify(payload),
      });
      const json = (await res.json().catch(() => ({}))) as ActionResponse;
      if (res.status === 401) {
        onAuthError();
        onToast('Session expired — reload page to sign in', false);
        return false;
      }
      if (!res.ok || !json.ok) {
        onToast(json.error || `Action failed (HTTP ${res.status})`, false);
        return false;
      }
      onToast(json.message || 'Done', true);
      await fetchStatus();
      if (refetchTimer) clearTimeout(refetchTimer);
      refetchTimer = setTimeout(() => void fetchStatus(), 700);
      return true;
    } catch {
      onToast('Failed to reach jj-dlp host', false);
      return false;
    } finally {
      busyKey = null;
    }
  }

  const sites = $derived(data?.sites ?? []);
  const streamers = $derived(data?.streamers ?? []);
  const siteById = $derived(new Map<number, LiveSite>(sites.map((s): [number, LiveSite] => [s.id, s])));

  const sorted = $derived([...streamers].sort(byLastLive));
  const liveList = $derived(sorted.filter((s) => s.live));
  const groups = $derived.by(() => {
    const rest = sorted.filter((s) => !s.live);
    return sites.map((site) => ({ site, list: rest.filter((s) => s.site_id === site.id) })).filter((g) => g.list.length > 0);
  });

  const addOptions = $derived(sites.filter((s) => s.can_add));
  const activeAddSite = $derived(addOptions.find((s) => String(s.id) === addSiteId) ?? addOptions[0]);
  const recordingCount = $derived(streamers.filter((s) => s.recording).length);

  const priorityStreamer = $derived(priorityFor === null ? undefined : streamers.find((s) => s.id === priorityFor));
  const prioritySite = $derived(priorityStreamer ? siteById.get(priorityStreamer.site_id) : undefined);

  const handleToggle = (s: LiveStreamer) =>
    void runAction({ action: s.enabled ? 'disable' : 'enable', streamer_id: s.id }, `streamer-${s.id}`);

  async function handleAdd(e: SubmitEvent) {
    e.preventDefault();
    const username = addName.trim();
    const site = activeAddSite;
    if (!site || !username) return;
    const ok = await runAction({ action: 'add', site_id: site.id, username }, 'add');
    if (ok) addName = '';
  }

  const cardClass = 'space-y-2.5 rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-3.5 sm:p-4';
  const fieldClass =
    'min-h-[44px] rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/80 px-3 text-base text-[var(--jj-text)] focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm';
  const moveBtn =
    'flex h-9 w-9 items-center justify-center rounded-lg border border-[var(--jj-border)] text-[var(--jj-muted)] transition-colors hover:border-[var(--jj-accent)] disabled:opacity-30';
</script>

{#snippet row(s: LiveStreamer)}
  <StreamerRow
    streamer={s}
    site={siteById.get(s.site_id)}
    {now}
    busy={busyKey === `streamer-${s.id}`}
    onToggle={handleToggle}
    onPriority={(st) => (priorityFor = st.id)}
    onRemove={(st) => (confirmRemove = { id: st.id, name: st.name })}
  />
{/snippet}

<div class="mx-auto max-w-3xl space-y-4">
  <!-- Add Streamer Form -->
  <form onsubmit={handleAdd} class="rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-3.5">
    <p class="mb-2.5 text-xs font-medium text-[var(--jj-muted)]">Add Streamer</p>
    <div class="flex flex-col gap-2 sm:flex-row">
      <select
        aria-label="Site"
        value={activeAddSite ? String(activeAddSite.id) : ''}
        onchange={(e) => (addSiteId = e.currentTarget.value)}
        class={[fieldClass, 'sm:w-44']}
      >
        {#each addOptions as s (s.id)}
          <option value={String(s.id)}>{s.name}</option>
        {/each}
      </select>
      <input
        type="text"
        bind:value={addName}
        placeholder="Username…"
        autocapitalize="none"
        autocorrect="off"
        spellcheck={false}
        class={[fieldClass, 'flex-1 placeholder:text-[var(--jj-muted)]/60']}
      />
      <button
        type="submit"
        disabled={!addName.trim() || !activeAddSite || busyKey === 'add'}
        class="flex min-h-[44px] shrink-0 items-center justify-center gap-1.5 rounded-lg bg-[var(--jj-accent)] px-4 text-sm font-semibold text-[#060913] transition-opacity hover:opacity-90 disabled:opacity-40 whitespace-nowrap"
      >
        <Plus class="h-4 w-4" />
        Add
      </button>
    </div>
  </form>

  <!-- Summary + Clear warnings -->
  <div class="flex flex-wrap items-center justify-between gap-2">
    <p class="font-mono text-xs text-[var(--jj-muted)] tabular-nums">
      {liveList.length} live · {recordingCount} recording · {streamers.length} total
    </p>
    {#if data?.any_warning}
      <button
        type="button"
        onclick={() => void runAction({ action: 'clear_warnings' }, 'clear_warnings')}
        disabled={busyKey === 'clear_warnings'}
        class="min-h-[40px] rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3.5 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] disabled:opacity-50"
      >
        Clear warnings
      </button>
    {/if}
  </div>

  {#if error}
    <div class="flex items-start gap-2 rounded-xl border border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 px-4 py-2.5 text-xs font-medium text-[var(--jj-danger)]">
      <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0" />
      <span>{error}</span>
    </div>
  {/if}

  {#each data?.problems ?? [] as p}
    <div class="flex items-start gap-2 rounded-xl border border-[var(--jj-warn)]/40 bg-[var(--jj-warn)]/10 px-4 py-2.5 text-xs font-medium text-[var(--jj-warn)]">
      <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0" />
      <span class="break-words">{p}</span>
    </div>
  {/each}

  {#if !data && !error}
    <p class="text-sm text-[var(--jj-muted)]">Loading livestreams…</p>
  {/if}

  {#if data && streamers.length === 0}
    <p class="text-sm text-[var(--jj-muted)]">No streamers yet. Pick a site and add a username above.</p>
  {/if}

  <!-- Live block -->
  {#if liveList.length > 0}
    <section class={cardClass}>
      <h2 class="font-display text-lg font-semibold text-[var(--jj-live)]">Live</h2>
      {#each liveList as s (s.id)}
        {@render row(s)}
      {/each}
    </section>
  {/if}

  <!-- Site blocks -->
  {#each groups as { site, list }, i (site.id)}
    {const up = $derived(i > 0 ? groups[i - 1].site.id : null)}
    {const down = $derived(i < groups.length - 1 ? groups[i + 1].site.id : null)}
    <section class={cardClass}>
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
        <h2 class="font-display max-w-full truncate text-lg font-semibold" style:color={siteColor(site.color)}>
          {site.name}
        </h2>
        {#if site.logging}<Chip label="LOGGING" color="var(--jj-muted)" />{/if}
        {#if site.paused}<Chip label="PAUSED" color="var(--jj-warn)" />{/if}
        <span class="ml-auto flex items-center gap-1.5 text-xs text-[var(--jj-muted)]">
          {#if site.check}
            <span style:color={site.check.ok ? 'var(--jj-live)' : 'var(--jj-danger)'}>
              {site.check.ok ? '●' : '✕'}
            </span>
          {/if}
          {nextCheckText(site, now)}
        </span>
        <span class="flex items-center gap-1">
          <button
            type="button"
            aria-label={`Move ${site.name} up`}
            disabled={up === null || busyKey === 'swap'}
            onclick={() => up !== null && void runAction({ action: 'swap_sites', a: site.id, b: up }, 'swap')}
            class={moveBtn}
          >
            <ChevronUp class="h-4 w-4" />
          </button>
          <button
            type="button"
            aria-label={`Move ${site.name} down`}
            disabled={down === null || busyKey === 'swap'}
            onclick={() => down !== null && void runAction({ action: 'swap_sites', a: site.id, b: down }, 'swap')}
            class={moveBtn}
          >
            <ChevronDown class="h-4 w-4" />
          </button>
        </span>
      </div>
      {#each list as s (s.id)}
        {@render row(s)}
      {/each}
    </section>
  {/each}

  <!-- Priority menu -->
  {#if priorityStreamer && prioritySite}
    {const st = $derived(priorityStreamer)}
    {const stSite = $derived(prioritySite)}
    <Modal onclose={() => (priorityFor = null)} rise={20}>
      <div class="flex items-center justify-between gap-3">
        <h3 class="truncate text-base font-semibold">{st.name} · Check frequency</h3>
        <button
          type="button"
          aria-label="Close"
          onclick={() => (priorityFor = null)}
          class="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg text-[var(--jj-muted)] hover:bg-[var(--jj-surface-hi)] hover:text-[var(--jj-text)]"
        >
          <X class="h-5 w-5" />
        </button>
      </div>
      {#if st.waiting_on}
        <p class="mt-2 text-xs text-[var(--jj-danger)]">warning: waiting on {st.waiting_on}</p>
      {/if}
      <div class="pb-safe mt-4 space-y-2">
        {#each CHECK_PRIORITIES as p (p)}
          {const active = $derived(p === st.priority)}
          <button
            type="button"
            disabled={busyKey === `priority-${st.id}`}
            onclick={async () => {
              priorityFor = null;
              if (!active) await runAction({ action: 'set_priority', streamer_id: st.id, priority: p }, `priority-${st.id}`);
            }}
            class={[
              'min-h-[44px] w-full rounded-lg border px-4 text-left text-sm transition-colors disabled:opacity-50',
              active
                ? 'border-[var(--jj-accent)] bg-[var(--jj-accent)] font-semibold text-[#060913]'
                : 'border-[var(--jj-border)] text-[var(--jj-text)] hover:border-[var(--jj-accent)]',
            ]}
          >
            {p} (every {intervalShort(stSite.intervals[p])})
          </button>
        {/each}
        <button
          type="button"
          onclick={async () => {
            priorityFor = null;
            await runAction({ action: 'set_pause_checking', streamer_id: st.id, paused: !st.pause_checking }, `pause-${st.id}`);
          }}
          class="min-h-[44px] w-full rounded-lg border border-[var(--jj-border)] px-4 text-left text-sm text-[var(--jj-warn)] transition-colors hover:border-[var(--jj-warn)]"
        >
          {st.pause_checking ? 'Resume checking' : 'Pause checking'}
        </button>
      </div>
    </Modal>
  {/if}

  <!-- Remove confirmation -->
  {#if confirmRemove}
    {const target = $derived(confirmRemove)}
    <Modal onclose={() => (confirmRemove = null)}>
      <h3 class="text-base font-semibold text-[var(--jj-text)]">Remove {target.name}?</h3>
      <p class="mt-1.5 text-sm text-[var(--jj-muted)]">This stops monitoring {target.name} and removes it from the list.</p>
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
            const { id } = target;
            confirmRemove = null;
            await runAction({ action: 'remove', streamer_id: id }, `streamer-${id}`);
          }}
          class="min-h-[44px] rounded-lg bg-[var(--jj-danger)] px-4 text-xs font-semibold text-white"
        >
          Remove streamer
        </button>
      </div>
    </Modal>
  {/if}
</div>
