<script lang="ts">
  import AlertTriangle from '@lucide/svelte/icons/triangle-alert';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import type { LiveSite, LiveStreamer } from '../lib/jjdlp-types';
  import { fmtAgo, fmtDur, intervalShort, pad2, siteColor } from '../lib/jjdlp-live';
  import Chip from './Chip.svelte';
  import UrlLine from './UrlLine.svelte';

  interface Props {
    streamer: LiveStreamer;
    site: LiveSite | undefined;
    now: number;
    busy: boolean;
    onToggle: (s: LiveStreamer) => void;
    onPriority: (s: LiveStreamer) => void;
    onRemove: (s: LiveStreamer) => void;
  }

  let { streamer: s, site, now, busy, onToggle, onPriority, onRemove }: Props = $props();

  function skipText(st: LiveStreamer, at: number): string | null {
    if (!st.skipping) return null;
    if (st.skip_ends_at !== null && !st.live) {
      const left = Math.max(0, st.skip_ends_at - at);
      return `Enabling in ${pad2(Math.floor(left / 60))}:${pad2(left % 60)}`;
    }
    return 'Skipping current stream...';
  }

  const dotColor = $derived(
    s.live && !s.enabled ? 'var(--jj-muted)' : s.recording ? 'var(--jj-accent)' : s.live ? 'var(--jj-live)' : 'var(--jj-muted)',
  );
  const liveFor = $derived(s.live && s.live_since !== null ? now - s.live_since : null);
  const skip = $derived(skipText(s, now));
  const hasWarn = $derived(s.restarts > 0 || s.interrupts > 0 || s.errors > 0);
  const borderClass = $derived(
    s.stalls > 0 ? 'border-[var(--jj-danger)]/60' : hasWarn ? 'border-[var(--jj-warn)]/60' : 'border-[var(--jj-border)]',
  );
  const intervalLabel = $derived(site ? intervalShort(site.intervals[s.priority]) : s.priority);
</script>

<div class={['rounded-xl border bg-[var(--jj-bg)]/50 px-3 py-2.5', borderClass]}>
  <div class="flex items-start gap-3">
    <span
      class={['mt-1.5 h-2.5 w-2.5 shrink-0 rounded-full', (s.live || s.recording) && 'animate-pulse']}
      style:background-color={dotColor}
      aria-hidden="true"
    ></span>
    <div class="min-w-0 flex-1">
      <div class="flex flex-wrap items-baseline gap-x-3 gap-y-0.5">
        <span class={['max-w-full truncate text-[15px] font-medium', s.enabled ? 'text-[var(--jj-text)]' : 'text-[var(--jj-muted)]']}>
          {s.name}
        </span>
        {#if s.resolution}<span class="text-xs text-[var(--jj-muted)]">{s.resolution}</span>{/if}
        {#if liveFor !== null}
          <span class="text-xs text-[var(--jj-muted)]">
            live for <span class="font-mono tabular-nums">{fmtDur(liveFor)}</span>
          </span>
        {/if}
        {#if skip}<span class="text-xs text-[var(--jj-warn)]">{skip}</span>{/if}
      </div>
      <div class="mt-0.5 flex min-w-0 gap-1 text-xs">
        <UrlLine url={s.url} color={siteColor(site?.color)} />
        {#if s.last_live !== null}
          <span class="shrink-0 text-[var(--jj-muted)]">· last live {fmtAgo(now - s.last_live)}</span>
        {/if}
      </div>
    </div>
  </div>

  <div class="mt-2 flex flex-wrap gap-1.5">
    {#if s.recording && s.enabled}<Chip label="RECORDING" color="var(--jj-accent)" />{/if}
    {#if s.stalls > 0}<Chip label={`STALLED ${s.stalls}×`} color="var(--jj-danger)" />{/if}
    {#if s.live}<Chip label="LIVE" color="var(--jj-live)" />{/if}
    {#if !s.live && !s.recording}<Chip label="OFFLINE" color="var(--jj-muted)" />{/if}
    {#if s.checking_paused}<Chip label="PAUSED" color="var(--jj-warn)" />{/if}
    {#if s.scheduled}<Chip label="SCHEDULED" color="var(--jj-muted)" />{/if}
    {#if s.restarts > 0}<Chip label={`RESTARTED ${s.restarts}×`} color="var(--jj-warn)" />{/if}
    {#if s.interrupts > 0}<Chip label={`INTERRUPT ${s.interrupts}×`} color="var(--jj-warn)" />{/if}
    {#if s.errors > 0}<Chip label={`ERROR ${s.errors}×`} color="var(--jj-warn)" />{/if}
    {#if s.logging}<Chip label="LOGGING" color="var(--jj-muted)" />{/if}
  </div>

  <div class="mt-2 flex items-center gap-2">
    <button
      type="button"
      role="switch"
      aria-checked={s.enabled}
      aria-label={`Record ${s.name}`}
      disabled={busy}
      onclick={() => onToggle(s)}
      class="flex min-h-[44px] items-center gap-2 pr-2 text-xs font-medium text-[var(--jj-text)] disabled:opacity-50"
    >
      <span class={['relative h-5 w-9 rounded-full transition-colors', s.enabled ? 'bg-[var(--jj-live)]' : 'bg-[var(--jj-border)]']}>
        <span class={['absolute top-0.5 h-4 w-4 rounded-full bg-white transition-all', s.enabled ? 'left-[1.125rem]' : 'left-0.5']}></span>
      </span>
      Record
    </button>

    <div class="ml-auto flex items-center gap-2">
      <button
        type="button"
        onclick={() => onPriority(s)}
        aria-label={`Check frequency ${s.priority} for ${s.name}`}
        class={[
          'min-h-[44px] min-w-[44px] rounded-lg border px-2.5 font-mono text-xs tabular-nums transition-colors hover:border-[var(--jj-accent)]',
          s.waiting_on ? 'border-[var(--jj-warn)]/70 text-[var(--jj-warn)]' : 'border-[var(--jj-border)] text-[var(--jj-muted)]',
        ]}
      >
        {intervalLabel}
      </button>
      <button
        type="button"
        onclick={() => onRemove(s)}
        aria-label={`Remove ${s.name}`}
        class="flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-danger)]/50 px-3 text-xs font-medium text-[var(--jj-danger)] transition-colors hover:bg-[var(--jj-danger)]/10"
      >
        <Trash2 class="h-3.5 w-3.5" />
        Remove
      </button>
    </div>
  </div>

  {#if s.issue}
    <p class="mt-2 flex items-start gap-1.5 text-xs text-[var(--jj-danger)]">
      <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0" />
      <span class="break-words">{s.issue}</span>
    </p>
  {/if}
</div>
