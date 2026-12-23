<script lang="ts">
  import { untrack } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Download from '@lucide/svelte/icons/download';
  import ImageIcon from '@lucide/svelte/icons/image';
  import Play from '@lucide/svelte/icons/play';
  import Star from '@lucide/svelte/icons/star';
  import type { PostItem, PostsActionPayload } from '../lib/jjdlp-types';
  import { slowClock } from '../lib/jjdlp-clock.svelte';
  import { canStream, formatAgo } from '../lib/jjdlp-posts';
  import { PlayMethod, useHlsVideo } from '../lib/jjdlp-hls.svelte';
  import { FAST_RATE, Hold, SLOW_RATE } from '../lib/jjdlp-hold';
  import { RateToggle } from '../lib/jjdlp-rate.svelte';
  import { PinchZoom } from '../lib/jjdlp-zoom.svelte';
  import { RAIL_BTN_CLASS } from '../lib/jjdlp-ui';
  import { safeHttpUrl } from '../lib/jjdlp-url';
  import MediaMenu from './MediaMenu.svelte';
  import PostThumbPreview from './PostThumbPreview.svelte';
  import ScrubBar from './ScrubBar.svelte';

  interface Props {
    post: PostItem;
    index: number;
    count: number;
    muted: boolean;
    onToggleMute: () => void;
    autoAdvance: boolean;
    onToggleAutoAdvance: () => void;
    onPrev: () => void;
    onNext: () => void;
    onLockChange: (locked: boolean) => void;
    onExit: () => void;
    accountUrl: string | undefined;
    onFilterAccount: (post: PostItem) => void;
    onAction: (payload: PostsActionPayload) => Promise<void>;
  }

  let { post, index, count, muted, onToggleMute, autoAdvance, onToggleAutoAdvance, onPrev, onNext, onLockChange, onExit, accountUrl, onFilterAccount, onAction }: Props = $props();

  const PLAY_ICON_MS = 2000;
  const ZONE_EDGE = 0.3;
  const HOLD_ZONE_START = 1 - ZONE_EDGE;
  // How long an item without a video (a photo, or a post that is not saved) is shown.
  const TIMED_MS = 5000;
  // A list longer than BAR_MAX shows its top-bar segments a page at a time, so they never get too thin to see.
  const BAR_MAX = 100;
  const BAR_PAGE = 90;

  // One <video> element lives for the whole viewer so iOS keeps it unlocked for sound after the first tap.
  let videoEl: HTMLVideoElement | undefined = $state();
  let fillEl: HTMLDivElement | undefined = $state();
  let paused = $state(false);
  let message = $state('');
  let showPlayIcon = $state(false);
  let timerPaused = $state(false);
  let timerMs = 0;
  let timerDone = false;

  // The post object is replaced when it changes (starring it, for one); effects that must only run for another post read this.
  const postId = $derived(post.id);
  const barPaged = $derived(count > BAR_MAX);
  const barStart = $derived(barPaged ? index - (index % BAR_PAGE) : 0);
  const barCount = $derived(barPaged ? Math.min(BAR_PAGE, count - barStart) : count);
  const barHasMore = $derived(barStart + barCount < count);
  const streamable = $derived(canStream(post));
  const isVideo = $derived(!post.photo);
  const hasVideo = $derived(isVideo && streamable);
  // The UI only stays hidden where it can be brought back by pinching, so not on unsaved posts.
  const uiHidden = $derived(zoom.hidden && streamable);
  const shownPaused = $derived(hasVideo ? paused : timerPaused);
  const mediaUrl = $derived(`/api/posts/media/${encodeURIComponent(postId)}`);
  const canSave = $derived(post.state === 'Remote' || post.state === 'Failed');
  const profileHref = $derived(safeHttpUrl(accountUrl ?? ''));
  const hqTiktok = $derived(post.hq && !post.photo && post.url.toLowerCase().includes('tiktok.com'));

  const play = new PlayMethod(() => 'posts', () => postId, () => hasVideo);
  const streamMethod = $derived(play.method === 'copy' || play.method === 'encode' ? play.method : null);

  const rateToggle = new RateToggle();

  const zoom = new PinchZoom(
    () => streamable,
    () => hold.destroy(),
  );

  const hold = new Hold(
    () => hasVideo && !zoom.zoomed,
    (side) => rateToggle.toggle(side === 'left' ? SLOW_RATE : FAST_RATE),
    HOLD_ZONE_START,
    ZONE_EDGE,
  );
  $effect(() => () => hold.destroy());

  $effect(() => {
    onLockChange(zoom.locked);
  });

  function stateNote(p: PostItem): string {
    switch (p.state) {
      case 'Ready':
        return 'Saved on host PC';
      case 'Queued':
        return 'Queued';
      case 'Downloading':
        return 'Downloading…';
      case 'Failed':
        return 'Download failed';
      default:
        return 'Not saved';
    }
  }

  $effect(() => {
    void postId;
    untrack(() => {
      paused = false;
      timerPaused = false;
      timerMs = 0;
      timerDone = false;
      // Zoom starts over for each item, but a hidden UI stays hidden.
      const keepClear = zoom.clear;
      zoom.reset();
      zoom.clear = keepClear;
    });
  });

  function applyRate() {
    const v = videoEl;
    if (!v) return;
    v.defaultPlaybackRate = rateToggle.rate;
    v.playbackRate = rateToggle.rate;
  }

  $effect(() => {
    void rateToggle.rate;
    void play.method;
    void postId;
    void videoEl;
    applyRate();
  });

  $effect(() => {
    void postId;
    void play.method;
    untrack(() => {
      message = '';
    });
  });

  useHlsVideo({
    video: () => videoEl,
    enabled: () => hasVideo && streamMethod !== null,
    scope: () => 'posts',
    id: () => postId,
    method: () => streamMethod ?? 'copy',
    onMessage: (m) => (message = m),
    onPlayBlocked: () => {
      paused = true;
    },
    autoPlay: () => true,
  });

  // Direct playback: the element's src is bound in the template; start it and release it afterwards.
  $effect(() => {
    const v = videoEl;
    if (!v || play.method !== 'direct') return;
    void postId;
    untrack(() => {
      v.muted = muted;
      v.play().catch((err: unknown) => {
        if (err instanceof DOMException && err.name === 'NotAllowedError') paused = true;
      });
    });
    return () => {
      v.pause();
      v.removeAttribute('src');
      v.load();
    };
  });

  $effect(() => {
    if (videoEl) videoEl.muted = muted;
  });

  // Shows the play icon when paused and hides it again after a moment.
  $effect(() => {
    if (!shownPaused) {
      showPlayIcon = false;
      return;
    }
    showPlayIcon = true;
    const t = window.setTimeout(() => (showPlayIcon = false), PLAY_ICON_MS);
    return () => window.clearTimeout(t);
  });

  // Fills the current top-bar segment from the video position, or runs the timer.
  $effect(() => {
    let raf = 0;
    let last = performance.now();
    const tick = (now: number) => {
      const dt = Math.min(100, Math.max(0, now - last));
      last = now;
      let frac = 0;
      if (hasVideo) {
        const v = videoEl;
        if (v) {
          const total = Number.isFinite(v.duration) && v.duration > 0 ? v.duration : (play.info?.duration ?? 0);
          frac = total > 0 ? v.currentTime / total : 0;
        }
      } else {
        if (!timerPaused && !timerDone) {
          timerMs = Math.min(TIMED_MS, timerMs + dt);
          if (timerMs >= TIMED_MS) {
            timerDone = true;
            if (autoAdvance) advance();
          }
        }
        frac = timerMs / TIMED_MS;
      }
      const f = fillEl;
      if (f) f.style.width = `${Math.min(1, Math.max(0, frac)) * 100}%`;
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  });

  /** Moves to the next item; from the last one the viewer closes. */
  function advance() {
    if (index >= count - 1) onExit();
    else onNext();
  }

  function togglePlay() {
    const v = videoEl;
    if (!v) return;
    if (v.paused) {
      v.muted = muted;
      v.play().catch(() => {});
    } else {
      v.pause();
    }
  }

  function toggleCurrent() {
    if (hasVideo) togglePlay();
    else timerPaused = !timerPaused;
  }

  function handleTap(e: MouseEvent & { currentTarget: HTMLElement }) {
    if (hold.consumeHold() || zoom.recentGesture()) return;
    if (zoom.zoomed) {
      toggleCurrent();
      return;
    }
    const rect = e.currentTarget.getBoundingClientRect();
    const frac = rect.width > 0 ? (e.clientX - rect.left) / rect.width : 0.5;
    if (frac < ZONE_EDGE) onPrev();
    else if (frac > 1 - ZONE_EDGE) {
      // A right-side tap on the last item closes the viewer.
      advance();
    } else toggleCurrent();
  }
</script>

<div class="relative mx-auto h-full w-full sm:max-w-[36rem]">
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    class={['absolute inset-0 select-none overflow-hidden [-webkit-touch-callout:none]', zoom.zoomed ? 'touch-none' : 'touch-manipulation']}
    {@attach zoom.attach}
    onclick={handleTap}
    {...hold.handlers}
  >
    <div class="relative h-full w-full" style={zoom.style}>
    <!-- svelte-ignore a11y_media_has_caption -->
    <video
      bind:this={videoEl}
      src={play.method === 'direct' ? mediaUrl : undefined}
      loop={!autoAdvance}
      playsinline
      preload="none"
      onplay={() => (paused = false)}
      onpause={(e) => {
        if (!e.currentTarget.ended) paused = true;
      }}
      onplaying={() => {
        message = '';
        applyRate();
      }}
      onloadedmetadata={applyRate}
      onended={() => {
        if (autoAdvance) advance();
      }}
      onerror={() => {
        if (play.method === 'direct') {
          message = "Can't play this video directly. Try HLS Copy or HLS Encode in the menu at the top right.";
        }
      }}
      class={['relative h-full w-full object-contain', !hasVideo && 'hidden']}
    ></video>
    {#if streamable && !isVideo}
      <img src={mediaUrl} alt={post.title || post.account} referrerpolicy="no-referrer" draggable="false" class="h-full w-full object-contain" />
    {:else if !streamable}
      <div class="flex h-full w-full items-center justify-center p-6">
        <div class="relative aspect-[3/4] w-full max-w-xs overflow-hidden rounded-xl border border-white/10 bg-black">
          <PostThumbPreview {post} />
        </div>
      </div>
    {/if}
    </div>
  </div>

  <div class={['pointer-events-none absolute inset-0 transition-[opacity,visibility] duration-150', uiHidden && 'invisible opacity-0']}>
    <div class="pointer-events-none absolute inset-x-0 top-[calc(max(0.5rem,env(safe-area-inset-top))+1rem)] flex justify-center">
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

    {#if message && hasVideo}
      <p class="pointer-events-none absolute inset-x-8 top-1/2 -translate-y-1/2 text-center text-sm text-white/80">{message}</p>
    {/if}

    {#if showPlayIcon && !message}
      <Play class="pointer-events-none absolute left-1/2 top-1/2 h-16 w-16 -translate-x-1/2 -translate-y-1/2 fill-current text-white/80" />
    {/if}

    <div class="pointer-events-none absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/80 via-black/40 to-transparent pb-[calc(max(1rem,env(safe-area-inset-bottom))+0.5rem)] pl-4 pr-20 pt-20">
      <p class="flex min-w-0 items-center text-sm font-semibold text-white">
        <button type="button" onclick={() => onFilterAccount(post)} class="pointer-events-auto -my-1 min-w-0 truncate py-1 hover:underline">@{post.account}</button>
        {#if post.photo}
          <ImageIcon class="ml-1.5 h-3.5 w-3.5 shrink-0 text-white/80" aria-label="Photo" />
        {/if}
        <span class="mx-1.5 shrink-0 text-white/50">·</span>
        {#if profileHref}
          <a href={profileHref} target="_blank" rel="noopener noreferrer" class="pointer-events-auto -my-1 min-w-0 truncate py-1 font-normal text-white/70 hover:text-white hover:underline">{post.site_name}</a>
        {:else}
          <span class="min-w-0 truncate font-normal text-white/70">{post.site_name}</span>
        {/if}
        <span class="mx-1.5 shrink-0 text-white/50">·</span>
        <span class="shrink-0 font-normal tabular-nums text-white/70">{formatAgo(post.posted_at ?? post.found_at, slowClock.now)}</span>
        {#if hqTiktok}
          <span class="mx-1.5 shrink-0 text-white/50">·</span>
          <span class="shrink-0 font-mono text-xs text-[var(--jj-live)]">HQ</span>
        {/if}
      </p>
      {#if !streamable}
        <p class="mt-0.5 text-xs font-medium text-white/80">{stateNote(post)}</p>
      {/if}
      {#if !streamable && post.error}
        <p class="mt-0.5 line-clamp-3 text-xs text-[var(--jj-danger)]">{post.error}</p>
      {/if}
      <p class="mt-1 line-clamp-3 text-sm leading-snug text-white/90">{post.title || '(no caption)'}</p>
    </div>

    <div class="pointer-events-none absolute bottom-[calc(max(1.5rem,env(safe-area-inset-bottom))+1.5rem)] right-3 flex flex-col items-center gap-4">
      {#if canSave}
        <button
          type="button"
          onclick={() => onAction({ action: 'download', id: post.id })}
          aria-label={post.state === 'Failed' ? 'Retry save' : 'Save file'}
          class={RAIL_BTN_CLASS}
        >
          <Download class="h-6 w-6" />
        </button>
      {/if}
      <button
        type="button"
        onclick={() => onAction({ action: 'set_starred', id: post.id, starred: !post.starred })}
        aria-label={post.starred ? 'Unstar' : 'Star'}
        class={[RAIL_BTN_CLASS, post.starred && 'text-[var(--jj-accent)]']}
      >
        <Star class={['h-6 w-6', post.starred && 'fill-current']} />
      </button>
    </div>

    <div class="pointer-events-none absolute inset-x-0 top-0 z-20 px-2 pt-[max(0.5rem,env(safe-area-inset-top))]">
      <div class={['flex', barPaged ? 'gap-px' : 'gap-[2px]']}>
        {#each { length: barCount } as _, i (i)}
          <!-- The long last segment means that more items follow this page. -->
          <div
            class={[
              'h-[3px] overflow-hidden rounded-full bg-white/30',
              barHasMore && i === barCount - 1 ? 'w-[12%] shrink-0' : 'min-w-0 flex-1',
            ]}
          >
            {#if barStart + i < index}
              <div class="h-full w-full bg-white"></div>
            {:else if barStart + i === index}
              <div bind:this={fillEl} class="h-full bg-white" style="width: 0%"></div>
            {/if}
          </div>
        {/each}
      </div>
    </div>

    {#if hasVideo}
      <MediaMenu
        label={play.info?.mediaLabel ?? null}
        {muted}
        {onToggleMute}
        autoAdvance={autoAdvance}
        {onToggleAutoAdvance}
        method={play.method}
        canCopy={play.info?.canCopy ?? true}
        onChoose={play.choose}
        class="absolute right-3 top-[calc(max(0.5rem,env(safe-area-inset-top))+1rem)] z-30"
      />
    {/if}
  </div>

  {#if hasVideo}
    <ScrubBar
      video={videoEl}
      knownDuration={play.info?.duration}
      class="pointer-events-none absolute inset-x-0 bottom-[env(safe-area-inset-bottom)]"
    />
  {/if}

  <div class={['absolute right-full top-[max(0.75rem,env(safe-area-inset-top))] mr-3 hidden md:block', uiHidden && 'invisible']}>
    <button type="button" onclick={onExit} aria-label="Back to posts" class={RAIL_BTN_CLASS}>
      <ArrowLeft class="h-6 w-6" />
    </button>
  </div>
  <div class={['absolute right-full top-1/2 mr-3 hidden -translate-y-1/2 md:block', uiHidden && 'invisible']}>
    <button type="button" onclick={onPrev} disabled={index <= 0} aria-label="Previous post" class={[RAIL_BTN_CLASS, 'disabled:opacity-30']}>
      <ChevronLeft class="h-6 w-6" />
    </button>
  </div>
  <div class={['absolute left-full top-1/2 ml-3 hidden -translate-y-1/2 md:block', uiHidden && 'invisible']}>
    <button type="button" onclick={onNext} disabled={index >= count - 1} aria-label="Next post" class={[RAIL_BTN_CLASS, 'disabled:opacity-30']}>
      <ChevronRight class="h-6 w-6" />
    </button>
  </div>
</div>
