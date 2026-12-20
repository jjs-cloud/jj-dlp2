<script lang="ts">
  import { untrack } from 'svelte';
  import Download from '@lucide/svelte/icons/download';
  import ImageIcon from '@lucide/svelte/icons/image';
  import Play from '@lucide/svelte/icons/play';
  import Star from '@lucide/svelte/icons/star';
  import type { PostItem, PostsActionPayload, ZoomView } from '../lib/jjdlp-types';
  import { slowClock } from '../lib/jjdlp-clock.svelte';
  import { canStream, formatAgo } from '../lib/jjdlp-posts';
  import { PlayMethod, useHlsVideo } from '../lib/jjdlp-hls.svelte';
  import { Hold } from '../lib/jjdlp-hold';
  import { TapScrub } from '../lib/jjdlp-scrub.svelte';
  import { PinchZoom } from '../lib/jjdlp-zoom.svelte';
  import { RAIL_BTN_CLASS, SLIDE_CLASS } from '../lib/jjdlp-ui';
  import MediaMenu from './MediaMenu.svelte';
  import PostThumbPreview from './PostThumbPreview.svelte';
  import ScrubBar from './ScrubBar.svelte';
  import ScrubOverlay from './ScrubOverlay.svelte';

  interface Props {
    post: PostItem;
    active: boolean;
    muted: boolean;
    onToggleMute: () => void;
    rate: number;
    onToggleRate: () => void;
    autoplay: boolean;
    onToggleAutoplay: () => void;
    stickyPaused: boolean;
    onStickyPausedChange: (paused: boolean) => void;
    onAction: (payload: PostsActionPayload) => Promise<void>;
    onZoomChange: (view: ZoomView) => void;
  }

  let {
    post,
    active,
    muted,
    onToggleMute,
    rate,
    onToggleRate,
    autoplay,
    onToggleAutoplay,
    stickyPaused,
    onStickyPausedChange,
    onAction,
    onZoomChange,
  }: Props = $props();

  const HOLD_ZONE_START = 0.62;

  let videoEl: HTMLVideoElement | undefined = $state();
  let paused = $state(false);
  let message = $state('');
  let readyState = $state(0);

  const streamable = $derived(canStream(post));
  const isVideo = $derived(!post.photo);
  const mediaUrl = $derived(`/api/posts/media/${encodeURIComponent(post.id)}`);
  const thumbUrl = $derived(post.has_thumb ? `/api/posts/thumb/${encodeURIComponent(post.id)}` : undefined);
  const canSave = $derived(post.state === 'Remote' || post.state === 'Failed');

  const play = new PlayMethod(() => 'posts', () => post.id, () => isVideo && streamable);
  const streamMethod = $derived(play.method === 'copy' || play.method === 'encode' ? play.method : null);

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
    void active;
    void play.method;
    message = '';
  });

  useHlsVideo({
    video: () => videoEl,
    enabled: () => active && streamMethod !== null,
    scope: () => 'posts',
    id: () => post.id,
    method: () => streamMethod ?? 'copy',
    onMessage: (m) => (message = m),
    onPlayBlocked: () => {
      if (active) paused = true;
    },
    autoPlay: () => autoplay && !stickyPaused,
  });

  $effect(() => {
    void play.method;
    if (videoEl) videoEl.muted = muted;
  });

  $effect(() => {
    void active;
    void streamable;
    void play.method;
    const v = videoEl;
    if (!v) return;
    v.defaultPlaybackRate = rate;
    v.playbackRate = rate;
  });

  $effect(() => {
    const isActive = active;
    const m = play.method;
    const ap = autoplay;
    const v = videoEl;
    if (!v) return;
    untrack(() => {
      if (isActive) {
        v.muted = muted;
        if (!ap || stickyPaused) {
          paused = true;
          v.pause();
          return;
        }
        if (m !== 'direct' && !v.src) return;
        v.play().catch((err: unknown) => {
          if (err instanceof DOMException && err.name === 'NotAllowedError' && active) paused = true;
        });
      } else {
        v.pause();
        if (m === 'direct') v.load();
        else v.currentTime = 0;
      }
    });
  });

  function togglePlay() {
    const v = videoEl;
    if (!v) return;
    if (v.paused) {
      onStickyPausedChange(false);
      v.muted = muted;
      v.play().catch(() => {});
    } else {
      onStickyPausedChange(true);
      v.pause();
    }
  }

  const zoom = new PinchZoom(
    () => active && isVideo && streamable,
    () => hold.destroy(),
  );

  $effect(() => {
    if (!active) {
      untrack(() => zoom.reset());
      return;
    }
    onZoomChange({ hidden: zoom.hidden, locked: zoom.locked });
  });

  const hold = new Hold(() => isVideo && streamable && !zoom.zoomed, () => onToggleRate(), HOLD_ZONE_START);
  $effect(() => () => hold.destroy());

  const scrub = new TapScrub(
    () => videoEl,
    () => active,
    () => {
      const v = videoEl;
      if (!v) return;
      if (v.paused) {
        togglePlay();
        return;
      }
      return () => {
        if (videoEl && !videoEl.paused) togglePlay();
      };
    },
  );

  function handleMediaClick(e: MouseEvent & { currentTarget: HTMLElement }) {
    if (hold.consumeHold() || zoom.recentGesture()) return;
    if (zoom.zoomed) {
      togglePlay();
      return;
    }
    scrub.handleTap(e);
  }
</script>

<section class={SLIDE_CLASS}>
  <div class="relative mx-auto h-full w-full sm:max-w-[36rem]">
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class={['absolute inset-0 select-none overflow-hidden [-webkit-touch-callout:none]', zoom.zoomed ? 'touch-none' : 'touch-manipulation']}
      use:zoom.action
      onclick={isVideo && streamable ? handleMediaClick : undefined}
      {...hold.handlers}
    >
      <div class="relative h-full w-full" style={zoom.style}>
        {#if streamable}
          {#if isVideo}
            {#if play.method === 'direct' && thumbUrl && readyState < 2}
              <img src={thumbUrl} alt="" draggable="false" class="pointer-events-none absolute inset-0 h-full w-full object-contain" />
            {/if}
            {#key play.method ?? 'pending'}
              <!-- svelte-ignore a11y_media_has_caption -->
              <video
                bind:this={videoEl}
                src={play.method === 'direct' ? mediaUrl : undefined}
                bind:readyState
                loop
                playsinline
                preload="none"
                onplay={() => (paused = false)}
                onpause={() => (paused = true)}
                onplaying={() => (message = '')}
                onerror={() => {
                  if (play.method === 'direct' && active) {
                    message = "Can't play this video directly. Try HLS Copy or HLS Encode in the menu at the top right.";
                  }
                }}
                class="relative h-full w-full object-contain"
              ></video>
            {/key}
          {:else}
            <img
              src={mediaUrl}
              alt={post.title || post.account}
              referrerpolicy="no-referrer"
              draggable="false"
              class="h-full w-full object-contain"
            />
          {/if}
        {:else}
          <div class="flex h-full w-full items-center justify-center p-6">
            <div class="relative aspect-[3/4] w-full max-w-xs overflow-hidden rounded-xl border border-white/10 bg-black">
              <PostThumbPreview {post} />
            </div>
          </div>
        {/if}
      </div>
    </div>

    <div class={['pointer-events-none absolute inset-0 transition-[opacity,visibility] duration-150', zoom.hidden && 'invisible opacity-0']}>
      {#if active && message && isVideo && streamable}
        <p class="pointer-events-none absolute inset-x-8 top-1/2 -translate-y-1/2 text-center text-sm text-white/80">
          {message}
        </p>
      {/if}

      {#if active && isVideo && streamable}
        <ScrubOverlay total={scrub.total} />
      {/if}

      {#if active && paused && !message && isVideo && streamable}
        <Play class="pointer-events-none absolute left-1/2 top-1/2 h-16 w-16 -translate-x-1/2 -translate-y-1/2 fill-current text-white/80" />
      {/if}

      <div class="pointer-events-none absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/80 via-black/40 to-transparent pb-[calc(max(1rem,env(safe-area-inset-bottom))+0.5rem)] pl-4 pr-20 pt-20">
        <p class="flex min-w-0 items-center text-sm font-semibold text-white">
          <span class="min-w-0 truncate">@{post.account}</span>
          {#if post.photo}
            <ImageIcon class="ml-1.5 h-3.5 w-3.5 shrink-0 text-white/80" aria-label="Photo" />
          {/if}
          <span class="mx-1.5 shrink-0 text-white/50">·</span>
          <span class="min-w-0 truncate font-normal text-white/70">{post.site_name}</span>
          <span class="mx-1.5 shrink-0 text-white/50">·</span>
          <span class="shrink-0 font-normal tabular-nums text-white/70">{formatAgo(post.posted_at ?? post.found_at, slowClock.now)}</span>
        </p>
        {#if !streamable}
          <p class="mt-0.5 text-xs font-medium text-white/80">{stateNote(post)}</p>
        {/if}
        {#if !streamable && post.error}
          <p class="mt-0.5 line-clamp-3 text-xs text-[var(--jj-danger)]">{post.error}</p>
        {/if}
        <p class="mt-1 line-clamp-3 text-sm leading-snug text-white/90">
          {post.title || '(no caption)'}
        </p>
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

      {#if active && isVideo && streamable}
        <MediaMenu
          label={play.info?.mediaLabel ?? null}
          {muted}
          {onToggleMute}
          {autoplay}
          {onToggleAutoplay}
          method={play.method}
          canCopy={play.info?.canCopy ?? true}
          onChoose={play.choose}
          class="absolute right-3 top-[max(0.75rem,env(safe-area-inset-top))] z-30"
        />
      {/if}
    </div>

    {#if active && isVideo && streamable}
      <ScrubBar
        video={videoEl}
        knownDuration={play.info?.duration}
        class="pointer-events-none absolute inset-x-0 bottom-[env(safe-area-inset-bottom)]"
      />
    {/if}
  </div>
</section>
