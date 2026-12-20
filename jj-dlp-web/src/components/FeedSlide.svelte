<script lang="ts">
  import type { PostItem, PostsActionPayload, ZoomView } from '../lib/jjdlp-types';
  import { SLIDE_CLASS } from '../lib/jjdlp-ui';
  import FeedSlideBody from './FeedSlideBody.svelte';

  interface Props {
    post: PostItem | null;
    active: boolean;
    near: boolean;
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

  let { post, near, ...rest }: Props = $props();
</script>

{#if !post}
  <section class={[SLIDE_CLASS, 'flex items-center justify-center']}>
    <p class="text-sm text-white/60">Post no longer available</p>
  </section>
{:else if !near}
  <section class={SLIDE_CLASS}></section>
{:else}
  <FeedSlideBody {post} {...rest} />
{/if}
