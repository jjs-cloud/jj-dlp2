<script lang="ts">
  import { untrack } from 'svelte';
  import { fade } from 'svelte/transition';
  import type { PostItem, PostsActionPayload } from '../lib/jjdlp-types';
  import { loadFeedPrefs, saveFeedPrefs } from '../lib/jjdlp-feed-prefs';
  import { canStream } from '../lib/jjdlp-posts';
  import FeedStage from './FeedStage.svelte';

  interface Props {
    ids: string[];
    startId: string;
    posts: PostItem[];
    onActiveChange: (post: PostItem) => void;
    onExit: () => void;
    accountUrl: (post: PostItem) => string | undefined;
    onFilterAccount: (post: PostItem) => void;
    onAction: (payload: PostsActionPayload) => Promise<void>;
  }

  let { ids, startId, posts, onActiveChange, onExit, accountUrl, onFilterAccount, onAction }: Props = $props();

  let active = $state(untrack(() => Math.max(0, ids.indexOf(startId))));
  const saved = loadFeedPrefs();
  let muted = $state(saved.muted);
  let autoAdvance = $state(saved.autoAdvance);
  let locked = $state(false);
  let swipe: { x: number; y: number } | null = null;
  const touchIds = new Set<number>();

  const postMap = $derived(new Map(posts.map((p) => [p.id, p])));
  const activePost = $derived(postMap.get(ids[active]) ?? null);
  const activeReady = $derived(activePost ? canStream(activePost) : false);

  $effect(() => {
    void activeReady;
    const id = ids[active];
    untrack(() => {
      const post = postMap.get(id);
      if (post) onActiveChange(post);
    });
  });

  $effect(() => {
    saveFeedPrefs({ muted, autoAdvance });
  });

  function next() {
    if (active < ids.length - 1) active += 1;
  }

  function prev() {
    if (active > 0) active -= 1;
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      onExit();
    } else if (e.key === 'ArrowRight') {
      e.preventDefault();
      next();
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      prev();
    }
  }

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
    if (dy > 80 && dy > Math.abs(dx) * 2) onExit();
  }
</script>

<svelte:window onkeydown={onKey} />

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
  class="fixed inset-0 z-[60] touch-none overscroll-none bg-black text-white"
>
  {#if activePost}
    <FeedStage
      post={activePost}
      index={active}
      count={ids.length}
      {muted}
      onToggleMute={() => (muted = !muted)}
      {autoAdvance}
      onToggleAutoAdvance={() => (autoAdvance = !autoAdvance)}
      onPrev={prev}
      onNext={next}
      onLockChange={(v) => (locked = v)}
      {onExit}
      accountUrl={accountUrl(activePost)}
      {onFilterAccount}
      {onAction}
    />
  {:else}
    <p class="flex h-full items-center justify-center text-sm text-white/60">Post no longer available</p>
  {/if}
</div>
