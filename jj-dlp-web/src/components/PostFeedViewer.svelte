<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronUp from '@lucide/svelte/icons/chevron-up';
  import type { PostItem, PostsActionPayload, ZoomView } from '../lib/jjdlp-types';
  import { canStream } from '../lib/jjdlp-posts';
  import { RateToggle } from '../lib/jjdlp-rate.svelte';
  import { RAIL_BTN_CLASS } from '../lib/jjdlp-ui';
  import FeedSlide from './FeedSlide.svelte';

  interface Props {
    ids: string[];
    startId: string;
    posts: PostItem[];
    onActiveChange: (post: PostItem) => void;
    onExit: () => void;
    onAction: (payload: PostsActionPayload) => Promise<void>;
  }

  let { ids, startId, posts, onActiveChange, onExit, onAction }: Props = $props();

  const SETTLE_MS = 100;
  const startIndex = untrack(() => Math.max(0, ids.indexOf(startId)));

  let scroller: HTMLDivElement | undefined = $state();
  let active = $state(startIndex);
  let muted = $state(false);
  let autoplay = $state(true);
  let stickyPaused = $state(false);
  let settleTimer = 0;
  let swipe: { x: number; y: number } | null = null;
  const touchIds = new Set<number>();
  let clearUi = $state(false);
  let locked = $state(false);

  const rateToggle = new RateToggle();
  const postMap = $derived(new Map(posts.map((p) => [p.id, p])));
  const activePost = $derived(postMap.get(ids[active]) ?? null);
  const activeReady = $derived(activePost ? canStream(activePost) : false);

  onMount(() => {
    if (scroller) scroller.scrollTop = startIndex * scroller.clientHeight;
    return () => clearTimeout(settleTimer);
  });

  $effect(() => {
    void activeReady;
    const id = ids[active];
    untrack(() => {
      const post = postMap.get(id);
      if (post) onActiveChange(post);
    });
  });

  function currentIndex(): number {
    const el = scroller;
    if (!el || el.clientHeight === 0) return active;
    return Math.min(ids.length - 1, Math.max(0, Math.round(el.scrollTop / el.clientHeight)));
  }

  function step(delta: number) {
    const el = scroller;
    if (!el) return;
    const target = Math.min(ids.length - 1, Math.max(0, currentIndex() + delta));
    el.scrollTo({ top: target * el.clientHeight, behavior: 'smooth' });
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' || e.key === 'ArrowLeft') {
      e.preventDefault();
      onExit();
    } else if (e.key === 'ArrowDown' || e.key === 'PageDown') {
      e.preventDefault();
      step(1);
    } else if (e.key === 'ArrowUp' || e.key === 'PageUp') {
      e.preventDefault();
      step(-1);
    }
  }

  function onResize() {
    if (scroller) scroller.scrollTop = active * scroller.clientHeight;
  }

  // Updates the active slide only once scrolling has stopped.
  function handleScroll() {
    clearTimeout(settleTimer);
    settleTimer = window.setTimeout(() => {
      const idx = currentIndex();
      if (idx !== active) active = idx;
    }, SETTLE_MS);
  }

  function handleZoomChange(view: ZoomView) {
    clearUi = view.hidden;
    locked = view.locked;
  }

  $effect(() => {
    void active;
    untrack(() => {
      clearUi = false;
      locked = false;
    });
  });

  function handlePointerDown(e: PointerEvent) {
    if (e.pointerType === 'mouse') {
      swipe = null;
      return;
    }
    touchIds.add(e.pointerId);
    swipe = touchIds.size > 1 || locked ? null : { x: e.clientX, y: e.clientY };
  }

  function handlePointerCancel(e: PointerEvent) {
    touchIds.delete(e.pointerId);
    swipe = null;
  }

  function handlePointerUp(e: PointerEvent) {
    touchIds.delete(e.pointerId);
    const s = swipe;
    swipe = null;
    if (!s || locked) return;
    const dx = e.clientX - s.x;
    const dy = e.clientY - s.y;
    if (dx > 80 && dx > Math.abs(dy) * 2) onExit();
  }
</script>

<svelte:window onkeydown={onKey} onresize={onResize} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  transition:fade|global={{ duration: 160 }}
  role="dialog"
  aria-modal="true"
  aria-label="Post feed"
  tabindex="-1"
  onpointerdown={handlePointerDown}
  onpointerup={handlePointerUp}
  onpointercancel={handlePointerCancel}
  class="fixed inset-0 z-[60] bg-black text-white"
>
  <div
    bind:this={scroller}
    onscroll={handleScroll}
    class={[
      'no-scrollbar h-full touch-pan-y snap-y snap-mandatory overscroll-contain',
      locked ? 'overflow-y-hidden' : 'overflow-y-auto',
    ]}
  >
    {#each ids as id, i (id)}
      <FeedSlide
        post={postMap.get(id) ?? null}
        active={i === active}
        near={Math.abs(i - active) <= 1}
        {muted}
        onToggleMute={() => (muted = !muted)}
        rate={rateToggle.rate}
        onToggleRate={rateToggle.toggle}
        {autoplay}
        onToggleAutoplay={() => (autoplay = !autoplay)}
        {stickyPaused}
        onStickyPausedChange={(paused) => (stickyPaused = paused)}
        {onAction}
        onZoomChange={handleZoomChange}
      />
    {/each}
  </div>

  <div class={['pointer-events-none absolute inset-x-0 top-0 flex justify-center pt-[max(0.75rem,env(safe-area-inset-top))] transition-[opacity,visibility] duration-150', clearUi && 'invisible opacity-0']}>
    <div class="flex h-12 items-center">
      {#if rateToggle.pill}
        {#key rateToggle.pill.id}
          <div
            in:scale|global={{ start: 0.9, duration: 150 }}
            out:fade|global={{ duration: 150 }}
            class="rounded-full bg-black/70 px-3 py-1 text-sm font-semibold tabular-nums text-white"
          >
            {rateToggle.pill.text}
          </div>
        {/key}
      {/if}
    </div>
  </div>

  <div class={['pointer-events-none absolute inset-x-0 top-0 flex items-start justify-between px-3 pt-[max(0.75rem,env(safe-area-inset-top))] transition-[opacity,visibility] duration-150', clearUi && 'invisible opacity-0']}>
    <button type="button" onclick={onExit} aria-label="Back to posts" class={RAIL_BTN_CLASS}>
      <ChevronLeft class="h-6 w-6" />
    </button>
  </div>

  <div class={['pointer-events-none absolute right-4 top-1/2 hidden -translate-y-1/2 flex-col gap-3 md:flex transition-[opacity,visibility] duration-150', clearUi && 'invisible opacity-0']}>
    <button
      type="button"
      onclick={() => step(-1)}
      disabled={active <= 0}
      aria-label="Previous post"
      class={[RAIL_BTN_CLASS, 'disabled:opacity-30']}
    >
      <ChevronUp class="h-6 w-6" />
    </button>
    <button
      type="button"
      onclick={() => step(1)}
      disabled={active >= ids.length - 1}
      aria-label="Next post"
      class={[RAIL_BTN_CLASS, 'disabled:opacity-30']}
    >
      <ChevronDown class="h-6 w-6" />
    </button>
  </div>
</div>
