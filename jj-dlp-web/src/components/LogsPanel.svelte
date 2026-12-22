<script lang="ts">
  import ArrowUpToLine from '@lucide/svelte/icons/arrow-up-to-line';
  import Check from '@lucide/svelte/icons/check';
  import Copy from '@lucide/svelte/icons/copy';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';

  import type { LogLevel } from '../lib/jjdlp-types';

  let { lines, levels = [] }: { lines: string[]; levels?: LogLevel[] } = $props();

  const TONES: Record<LogLevel, string> = {
    error: 'text-[var(--jj-log-danger)]',
    warn: 'text-[var(--jj-warn)]',
    good: 'text-[var(--jj-live)]',
    info: 'text-[var(--jj-log-text)]',
  };

  let query = $state('');
  let pinned = $state(true);
  let copied = $state(false);
  let box: HTMLDivElement | undefined = $state();

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const rows = lines.map((line, i) => ({ line, level: levels[i] ?? 'info' }));
    if (!q) return rows;
    return rows.filter((row) => row.line.toLowerCase().includes(q));
  });

  $effect(() => {
    void filtered;
    if (box && pinned) box.scrollTop = 0;
  });

  function handleScroll() {
    if (!box) return;
    const atTop = box.scrollTop <= 16;
    if (atTop !== pinned) pinned = atTop;
  }

  async function copyAll() {
    try {
      await navigator.clipboard.writeText(filtered.map((row) => row.line).join('\n'));
      copied = true;
      setTimeout(() => (copied = false), 1800);
    } catch {
      // Ignore clipboard failures in insecure contexts
    }
  }

  /** Splits `YYYY-MM-DD HH:MM:SS  text` so the timestamp can be dimmed; it is empty when absent. */
  function splitStamp(line: string): [string, string] {
    const found = /^(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d) {2}(.*)$/.exec(line);
    return found ? [found[1], found[2]] : ['', line];
  }
</script>

<div class="flex h-full flex-col gap-4">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <div>
      <h2 class="text-lg font-semibold text-[var(--jj-text)]">Engine</h2>
      <p class="text-xs text-[var(--jj-muted)] tabular-nums">Showing {filtered.length} of {lines.length} recent lines</p>
    </div>

    <div class="flex w-full items-center gap-2 sm:w-auto">
      <div class="relative flex-1 sm:w-64">
        <Search class="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--jj-muted)]" />
        <input
          type="text"
          bind:value={query}
          placeholder="Filter log lines…"
          class="min-h-[44px] w-full rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] pl-9 pr-9 text-base text-[var(--jj-text)] placeholder:text-[var(--jj-muted)]/60 focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
        />
        {#if query}
          <button
            type="button"
            onclick={() => (query = '')}
            aria-label="Clear filter"
            class="absolute right-1 top-1/2 flex h-9 w-9 -translate-y-1/2 items-center justify-center rounded-md text-[var(--jj-muted)] hover:text-[var(--jj-text)]"
          >
            <X class="h-4 w-4" />
          </button>
        {/if}
      </div>

      <button
        type="button"
        onclick={() => {
          pinned = true;
          if (box) box.scrollTop = 0;
        }}
        class={[
          'flex min-h-[44px] items-center gap-1.5 rounded-lg border px-3 text-xs font-medium transition-colors whitespace-nowrap',
          pinned
            ? 'border-[var(--jj-accent)] bg-[var(--jj-accent)]/15 text-[var(--jj-accent)]'
            : 'border-[var(--jj-border)] bg-[var(--jj-surface)] text-[var(--jj-text)]',
        ]}
      >
        <ArrowUpToLine class="h-4 w-4" />
        <span class="hidden sm:inline">{pinned ? 'Auto-scroll' : 'Jump latest'}</span>
      </button>

      <button
        type="button"
        onclick={copyAll}
        class="flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
      >
        {#if copied}<Check class="h-4 w-4 text-[var(--jj-live)]" />{:else}<Copy class="h-4 w-4" />{/if}
        <span class="hidden sm:inline">{copied ? 'Copied' : 'Copy'}</span>
      </button>
    </div>
  </div>

  <div
    bind:this={box}
    onscroll={handleScroll}
    class="min-h-[360px] flex-1 overflow-y-auto rounded-xl border border-[var(--jj-border)] bg-[var(--jj-bg)]/80 p-4 font-mono text-xs leading-6 text-[var(--jj-text)]/90"
  >
    {#if filtered.length === 0}
      <p class="text-[var(--jj-muted)]">No log lines match your filter.</p>
    {:else}
      <div class="space-y-1">
        {#each filtered as row}
          {const [stamp, message] = $derived(splitStamp(row.line))}
          <div class="flex gap-3.5">
            {#if stamp}<span class="shrink-0 text-[var(--jj-log-muted)]">{stamp}</span>{/if}
            <span class={['min-w-0 break-words', TONES[row.level]]}>{message}</span>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>
