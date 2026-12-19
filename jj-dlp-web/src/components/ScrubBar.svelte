<script lang="ts">
  interface Props {
    video: HTMLVideoElement | undefined;
    class?: string;
    showTimes?: boolean;
    /** The full length in seconds when it is known before the media reports it. */
    knownDuration?: number | null;
  }

  let { video, class: className = '', showTimes = false, knownDuration = null }: Props = $props();

  const PENDING_GIVE_UP_MS = 90_000;

  let track: HTMLDivElement | undefined = $state();
  let fill: HTMLDivElement | undefined = $state();
  let timeEl: HTMLDivElement | undefined = $state();
  let drag = $state<{ time: number; total: number } | null>(null);
  let dragging = false;
  let pending: { time: number; at: number } | null = null;

  function formatTime(secs: number): string {
    const total = Math.max(0, Math.floor(secs));
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const s = total % 60;
    const ss = s.toString().padStart(2, '0');
    return h > 0 ? `${h}:${m.toString().padStart(2, '0')}:${ss}` : `${m}:${ss}`;
  }

  /** How far the media can be played right now: the duration, or the end of the seekable range while the duration is unknown. */
  function mediaEnd(v: HTMLVideoElement): number {
    if (Number.isFinite(v.duration) && v.duration > 0) return v.duration;
    return v.seekable.length > 0 ? v.seekable.end(v.seekable.length - 1) : 0;
  }

  $effect(() => {
    let raf = 0;
    const tick = () => {
      const v = video;
      if (v) {
        const avail = mediaEnd(v);
        const total = Math.max(knownDuration ?? 0, avail);
        if (pending) {
          if (avail + 0.5 >= pending.time) {
            v.currentTime = pending.time;
            pending = null;
          } else if (Date.now() - pending.at > PENDING_GIVE_UP_MS) {
            pending = null;
          }
        }
        const shown = pending ? pending.time : v.currentTime;
        if (fill && !dragging) {
          const frac = total > 0 ? shown / total : 0;
          fill.style.width = `${Math.min(1, Math.max(0, frac)) * 100}%`;
        }
        if (timeEl) {
          const text = `${formatTime(shown)} / ${formatTime(total)}`;
          if (timeEl.textContent !== text) timeEl.textContent = text;
        }
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  });

  function seek(clientX: number) {
    const v = video;
    if (!v || !track) return;
    const avail = mediaEnd(v);
    const total = Math.max(knownDuration ?? 0, avail);
    if (total <= 0) return;
    const rect = track.getBoundingClientRect();
    const frac = rect.width > 0 ? Math.min(1, Math.max(0, (clientX - rect.left) / rect.width)) : 0;
    const target = frac * total;
    if (target > avail + 1) {
      pending = { time: target, at: Date.now() };
    } else {
      pending = null;
      v.currentTime = target;
    }
    if (fill) fill.style.width = `${frac * 100}%`;
    drag = { time: target, total };
  }

  function endDrag() {
    dragging = false;
    drag = null;
  }
</script>

<div class={className}>
  {#if showTimes}<div bind:this={timeEl} class="mb-0.5 text-right text-xs tabular-nums text-white/70"></div>{/if}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    class="pointer-events-auto relative flex h-6 touch-none items-end"
    onpointerdown={(e) => {
      e.stopPropagation();
      e.currentTarget.setPointerCapture(e.pointerId);
      dragging = true;
      seek(e.clientX);
    }}
    onpointermove={(e) => {
      if (dragging) seek(e.clientX);
    }}
    onpointerup={(e) => {
      e.stopPropagation();
      endDrag();
    }}
    onpointercancel={endDrag}
    onclick={(e) => e.stopPropagation()}
  >
    {#if drag && !showTimes}
      <div class="pointer-events-none absolute bottom-full left-1/2 mb-2 -translate-x-1/2 rounded-md bg-black/70 px-2 py-0.5 text-xs tabular-nums text-white">
        {formatTime(drag.time)} / {formatTime(drag.total)}
      </div>
    {/if}
    <div bind:this={track} class={['w-full bg-white/25 transition-[height] duration-100', drag ? 'h-1.5' : 'h-0.5']}>
      <div bind:this={fill} class="h-full bg-white" style="width: 0%"></div>
    </div>
  </div>
</div>
