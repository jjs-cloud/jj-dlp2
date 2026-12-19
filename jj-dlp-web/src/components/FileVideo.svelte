<script lang="ts">
  import type { FileItem } from '../lib/jjdlp-types';
  import { PlayMethod, useHlsVideo } from '../lib/jjdlp-hls.svelte';
  import { Hold } from '../lib/jjdlp-hold';
  import { RateToggle } from '../lib/jjdlp-rate.svelte';
  import { TapScrub } from '../lib/jjdlp-scrub.svelte';
  import MediaMenu from './MediaMenu.svelte';
  import ScrubBar from './ScrubBar.svelte';
  import ScrubOverlay from './ScrubOverlay.svelte';

  let { file }: { file: FileItem } = $props();

  const HOLD_ZONE_START = 0.62;

  let videoEl: HTMLVideoElement | undefined = $state();
  let message = $state('');
  let muted = $state(false);

  const play = new PlayMethod(() => 'files', () => file.id, () => true);
  const rateToggle = new RateToggle();
  const streamMethod = $derived(play.method === 'copy' || play.method === 'encode' ? play.method : null);

  $effect(() => {
    void play.method;
    message = '';
  });

  useHlsVideo({
    video: () => videoEl,
    enabled: () => streamMethod !== null,
    scope: () => 'files',
    id: () => file.id,
    method: () => streamMethod ?? 'copy',
    onMessage: (m) => (message = m),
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
    void videoEl;
    applyRate();
  });

  $effect(() => {
    void play.method;
    if (videoEl) videoEl.muted = muted;
  });

  const hold = new Hold(() => play.method !== null && message === '', () => rateToggle.toggle(), HOLD_ZONE_START);
  $effect(() => () => hold.destroy());

  const scrub = new TapScrub(
    () => videoEl,
    () => true,
    () => {
      const video = videoEl;
      if (!video) return;
      if (video.paused) {
        void video.play().catch(() => {});
        return;
      }
      return () => {
        if (videoEl && !videoEl.paused) videoEl.pause();
      };
    },
  );

  function handleError() {
    if (play.method === 'direct') {
      message = "This browser can't play the file directly. Try HLS Copy or HLS Encode in the menu at the top right.";
    }
  }
</script>

{#if !play.info || !play.method}
  <p class="w-full text-center text-sm text-white/70">Loading…</p>
{:else}
  <div class="flex h-full w-full flex-col">
    <div class="relative flex min-h-0 flex-1 items-center justify-center">
      {#key `${file.id}:${play.method}`}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video
          bind:this={videoEl}
          src={play.method === 'direct' ? `/api/files/media/${file.id}` : undefined}
          onvolumechange={(e) => (muted = e.currentTarget.muted)}
          controls
          autoplay
          playsinline
          preload="metadata"
          onerror={handleError}
          onplaying={() => {
            message = '';
            applyRate();
          }}
          onloadedmetadata={applyRate}
          class="file-video h-full w-full object-contain"
        ></video>
      {/key}
      <!-- Leave the top-left corner uncovered so iOS's native fullscreen button remains tappable. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div
        class="absolute inset-x-0 bottom-14 top-0 touch-manipulation select-none [-webkit-touch-callout:none]"
        style="clip-path: polygon(4rem 0, 100% 0, 100% 100%, 0 100%, 0 4rem, 4rem 4rem);"
        onclick={(e) => {
          if (!hold.consumeHold()) scrub.handleTap(e);
        }}
        {...hold.handlers}
      ></div>
      <MediaMenu
        label={play.info.mediaLabel}
        {muted}
        onToggleMute={() => (muted = !muted)}
        method={play.method}
        canCopy={play.info.canCopy}
        onChoose={play.choose}
        class="absolute right-3 top-3 z-30"
      />
      <ScrubOverlay total={scrub.total} />
      {#if rateToggle.pill}
        {#key rateToggle.pill.id}
          <div class="pointer-events-none absolute left-1/2 top-3 -translate-x-1/2 rounded-full bg-black/60 px-3 py-1 text-sm font-semibold tabular-nums text-white backdrop-blur-sm">
            {rateToggle.pill.text}
          </div>
        {/key}
      {/if}
      {#if message}
        <p class="pointer-events-none absolute inset-x-6 top-1/2 -translate-y-1/2 text-center text-sm text-white/80">
          {message}
        </p>
      {/if}
    </div>
    <ScrubBar
      video={videoEl}
      showTimes
      knownDuration={play.info.duration}
      class="w-full shrink-0 px-3 pb-[max(0.5rem,env(safe-area-inset-bottom))]"
    />
  </div>
{/if}
