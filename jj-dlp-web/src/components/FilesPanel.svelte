<script module lang="ts">
  import { sessionSet } from '../lib/jjdlp-session.svelte';

  // Every group starts collapsed in a new session.
  const expanded = sessionSet<string>('jjdlp_web_expanded_files');
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Play from '@lucide/svelte/icons/play';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import Wrench from '@lucide/svelte/icons/wrench';
  import X from '@lucide/svelte/icons/x';
  import type { FileItem, FileJob, FilesListPayload } from '../lib/jjdlp-types';
  import { share } from '../lib/jjdlp-share';
  import FileVideo from './FileVideo.svelte';

  let { onAuthError }: { onAuthError: () => void } = $props();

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

  function groupFiles(list: FileItem[]): SiteGroup[] {
    const sites = new Map<string, Map<string, FileItem[]>>();
    for (const file of list) {
      const site = file.site || OTHER;
      const streamer = file.streamer || OTHER;
      let streamers = sites.get(site);
      if (!streamers) {
        streamers = new Map();
        sites.set(site, streamers);
      }
      const bucket = streamers.get(streamer);
      if (bucket) bucket.push(file);
      else streamers.set(streamer, [file]);
    }
    return [...sites.entries()]
      .sort(([a], [b]) => compareGroupNames(a, b))
      .map(([siteName, streamers]) => {
        const groups = [...streamers.entries()]
          .sort(([a], [b]) => compareGroupNames(a, b))
          .map(([name, bucket]) => ({
            key: `${siteName}\u0000${name}`,
            name,
            files: [...bucket].sort((a, b) => collator.compare(a.name, b.name)),
          }));
        return {
          key: siteName,
          name: siteName,
          count: groups.reduce((n, g) => n + g.files.length, 0),
          streamers: groups,
        };
      });
  }

  let files = $state.raw<FileItem[]>([]);
  let loading = $state(true);
  let error = $state('');
  let playing = $state.raw<FileItem | null>(null);
  let jobs = $state.raw<FileJob[]>([]);
  let selected = $state.raw<FileItem | null>(null);
  let confirming = $state(false);
  let confirmingDelete = $state(false);
  let actionError = $state('');

  async function load(silent = false) {
    if (!silent) loading = true;
    try {
      const res = await fetch('/api/files/list', { cache: 'no-store', credentials: 'same-origin' });
      if (res.status === 401) {
        onAuthError();
        error = 'Authentication required';
        return;
      }
      const data = (await res.json()) as FilesListPayload;
      if (!res.ok || !Array.isArray(data.files)) {
        error = `Host returned HTTP ${res.status}`;
        return;
      }
      files = share(files, data.files);
      jobs = share(jobs, Array.isArray(data.jobs) ? data.jobs : []);
      error = '';
    } catch {
      error = 'jj-dlp host not reachable';
    } finally {
      if (!silent) loading = false;
    }
  }

  onMount(() => {
    void load();
  });

  const anyRunning = $derived(jobs.some((job) => job.state === 'running'));

  $effect(() => {
    if (!anyRunning) return;
    const timer = setInterval(() => void load(true), JOB_POLL_MS);
    return () => clearInterval(timer);
  });

  $effect(() => {
    if (!confirming) return;
    const timer = setTimeout(() => (confirming = false), CONFIRM_MS);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (!confirmingDelete) return;
    const timer = setTimeout(() => (confirmingDelete = false), CONFIRM_MS);
    return () => clearTimeout(timer);
  });

  async function post(body: Record<string, string>) {
    actionError = '';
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
      if (!res.ok || !data.ok) actionError = data.error || `Host returned HTTP ${res.status}`;
    } catch {
      actionError = 'jj-dlp host not reachable';
    }
    void load(true);
  }

  function closeSheet() {
    selected = null;
    confirming = false;
    confirmingDelete = false;
  }

  function playSelected() {
    if (selected) playing = selected;
    closeSheet();
  }

  function fixupSelected() {
    if (!selected) return;
    if (!confirming) {
      confirming = true;
      confirmingDelete = false;
      return;
    }
    const id = selected.id;
    closeSheet();
    void post({ action: 'fixup', id });
  }

  function deleteSelected() {
    if (!selected) return;
    if (!confirmingDelete) {
      confirmingDelete = true;
      confirming = false;
      return;
    }
    const id = selected.id;
    closeSheet();
    void post({ action: 'delete', id });
  }

  const groups = $derived(groupFiles(files));

  // Every site and streamer header.
  const groupKeys = $derived(groups.flatMap((site) => [site.key, ...site.streamers.map((s) => s.key)]));
  const anyCollapsed = $derived(groupKeys.some((key) => !expanded.value.has(key)));
  const anyExpanded = $derived(groupKeys.some((key) => expanded.value.has(key)));

  function toggle(key: string) {
    const next = new Set(expanded.value);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    expanded.value = next;
  }

  const groupBtn =
    'min-h-[44px] flex-1 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] disabled:opacity-50';
  const errorBox = 'rounded-xl border border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 px-4 py-3 text-sm text-[var(--jj-danger)]';
</script>

<div class="flex h-full flex-col gap-4">
  <div class="flex items-center justify-between gap-3">
    <div>
      <h2 class="text-lg font-semibold text-[var(--jj-text)]">Files</h2>
      <p class="text-xs text-[var(--jj-muted)] tabular-nums">{files.length} {files.length === 1 ? 'file' : 'files'}</p>
    </div>
    <button
      type="button"
      onclick={() => void load()}
      disabled={loading}
      class="flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] disabled:opacity-60"
    >
      <RefreshCw class={['h-4 w-4', loading && 'animate-spin']} />
      <span>Refresh</span>
    </button>
  </div>

  {#if actionError}
    <p class={errorBox}>{actionError}</p>
  {/if}

  {#if jobs.length > 0}
    <div class="space-y-2 rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] px-4 py-3 text-sm">
      {#each jobs as job, idx (`${idx}-${job.name}`)}
        <div class="flex items-center gap-3">
          <p
            class={[
              'min-w-0 flex-1 break-words',
              job.state === 'failed'
                ? 'text-[var(--jj-danger)]'
                : job.state === 'done'
                  ? 'text-[var(--jj-live)]'
                  : job.state === 'cancelled'
                    ? 'text-[var(--jj-muted)]'
                    : 'text-[var(--jj-text)]',
            ]}
          >
            {job.state === 'running' ? `Fixing ${job.name}…` : job.message}
          </p>
          {#if job.state === 'running'}
            <button
              type="button"
              onclick={() => void post({ action: 'cancel' })}
              class="min-h-[36px] shrink-0 rounded-md border border-[var(--jj-danger)]/50 px-3 text-xs font-medium text-[var(--jj-danger)] hover:bg-[var(--jj-danger)]/10"
            >
              Cancel
            </button>
          {/if}
        </div>
      {/each}
    </div>
  {/if}

  {#if error}
    <p class={errorBox}>{error}</p>
  {/if}

  {#if !error && !loading && files.length === 0}
    <p class="rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] px-4 py-6 text-center text-sm text-[var(--jj-muted)]">
      No files found.
    </p>
  {/if}

  {#if groups.length > 0}
    <div class="flex gap-2">
      <button type="button" onclick={() => (expanded.value = new Set(groupKeys))} disabled={!anyCollapsed} class={groupBtn}>
        Expand all
      </button>
      <button type="button" onclick={() => (expanded.value = new Set())} disabled={!anyExpanded} class={groupBtn}>
        Collapse all
      </button>
    </div>
  {/if}

  <div class="space-y-3">
    {#each groups as site (site.key)}
      {const siteOpen = $derived(expanded.value.has(site.key))}
      <section class="overflow-hidden rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)]">
        <button
          type="button"
          onclick={() => toggle(site.key)}
          aria-expanded={siteOpen}
          class="flex min-h-[48px] w-full items-center gap-2 px-3 text-left text-sm font-semibold text-[var(--jj-text)] hover:bg-[var(--jj-surface-hi)]"
        >
          {#if siteOpen}<ChevronDown class="h-4 w-4 shrink-0" />{:else}<ChevronRight class="h-4 w-4 shrink-0" />{/if}
          <span class="min-w-0 flex-1 truncate">{site.name}</span>
          <span class="font-mono text-xs font-normal text-[var(--jj-muted)] tabular-nums">{site.count}</span>
        </button>

        {#if siteOpen}
          {#each site.streamers as streamer (streamer.key)}
            {const open = $derived(expanded.value.has(streamer.key))}
            <div class="border-t border-[var(--jj-border)]">
              <button
                type="button"
                onclick={() => toggle(streamer.key)}
                aria-expanded={open}
                class="flex min-h-[44px] w-full items-center gap-2 pl-6 pr-3 text-left text-sm font-medium text-[var(--jj-accent)] hover:bg-[var(--jj-surface-hi)]"
              >
                {#if open}<ChevronDown class="h-4 w-4 shrink-0" />{:else}<ChevronRight class="h-4 w-4 shrink-0" />{/if}
                <span class="min-w-0 flex-1 truncate">{streamer.name}</span>
                <span class="font-mono text-xs font-normal text-[var(--jj-muted)] tabular-nums">{streamer.files.length}</span>
              </button>

              {#if open}
                {#each streamer.files as file (file.id)}
                  <button
                    type="button"
                    onclick={() => (selected = file)}
                    class="flex min-h-[44px] w-full items-center gap-2.5 py-2 pl-12 pr-3 text-left text-sm text-[var(--jj-text)] hover:bg-[var(--jj-surface-hi)]"
                  >
                    <Play class="h-3.5 w-3.5 shrink-0 text-[var(--jj-muted)]" />
                    <span class="min-w-0 flex-1 break-words">{file.name}</span>
                    <span class="shrink-0 font-mono text-xs text-[var(--jj-muted)] tabular-nums">{humanSize(file.size)}</span>
                  </button>
                {/each}
              {/if}
            </div>
          {/each}
        {/if}
      </section>
    {/each}
  </div>

  {#if selected}
    {const sel = $derived(selected)}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="fixed inset-0 z-40 flex flex-col justify-end bg-black/60" onclick={closeSheet}>
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div
        class="space-y-3 rounded-t-2xl border-t border-[var(--jj-border)] bg-[var(--jj-surface)] px-4 pt-4 pb-[max(1rem,env(safe-area-inset-bottom))]"
        onclick={(e) => e.stopPropagation()}
      >
        <h3 class="text-base font-semibold text-[var(--jj-text)]">File Options</h3>
        <p class="break-words text-sm font-medium text-[var(--jj-muted)]">{sel.name}</p>
        <button
          type="button"
          onclick={playSelected}
          class="flex min-h-[48px] w-full items-center justify-center gap-2 rounded-xl bg-[var(--jj-accent)] text-sm font-semibold text-[var(--jj-bg)]"
        >
          <Play class="h-4 w-4" />
          Play
        </button>
        <button
          type="button"
          onclick={fixupSelected}
          disabled={sel.fixing || anyRunning}
          class={[
            'flex min-h-[48px] w-full items-center justify-center gap-2 rounded-xl border text-sm font-semibold transition-colors disabled:opacity-50',
            confirming
              ? 'border-[var(--jj-warn)] bg-[var(--jj-warn)]/15 text-[var(--jj-warn)]'
              : 'border-[var(--jj-border)] text-[var(--jj-text)]',
          ]}
        >
          <Wrench class="h-4 w-4" />
          {sel.fixing ? 'Fixing…' : anyRunning ? 'Fixup running' : confirming ? 'Tap again to Fixup' : 'Fixup'}
        </button>
        <button
          type="button"
          onclick={deleteSelected}
          disabled={sel.fixing}
          class={[
            'flex min-h-[48px] w-full items-center justify-center gap-2 rounded-xl border text-sm font-semibold transition-colors disabled:opacity-50',
            confirmingDelete
              ? 'border-[var(--jj-danger)] bg-[var(--jj-danger)] text-white'
              : 'border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 text-[var(--jj-danger)]',
          ]}
        >
          <Trash2 class="h-4 w-4" />
          {confirmingDelete ? 'Delete?' : 'Delete'}
        </button>
        <button type="button" onclick={closeSheet} class="min-h-[44px] w-full rounded-xl text-sm text-[var(--jj-muted)]">Close</button>
      </div>
    </div>
  {/if}

  {#if playing}
    {const file = $derived(playing)}
    <div class="fixed inset-0 z-50 flex flex-col bg-black">
      <div class="flex items-center gap-3 px-3 py-2 pt-[max(0.5rem,env(safe-area-inset-top))]">
        <span class="min-w-0 flex-1 truncate text-sm text-white/90">{file.name}</span>
        <button
          type="button"
          onclick={() => (playing = null)}
          aria-label="Close player"
          class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-white/10 text-white hover:bg-white/20"
        >
          <X class="h-5 w-5" />
        </button>
      </div>
      <div class="flex min-h-0 flex-1 items-center justify-center">
        {#key file.id}
          <FileVideo {file} />
        {/key}
      </div>
    </div>
  {/if}
</div>
