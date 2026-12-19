<script lang="ts">
  import ImageIcon from '@lucide/svelte/icons/image';
  import Video from '@lucide/svelte/icons/video';
  import type { PostItem } from '../lib/jjdlp-types';

  let { post, dimmed = false }: { post: PostItem; dimmed?: boolean } = $props();

  let failed = $state(false);
</script>

{#if !post.has_thumb || failed}
  <div class="flex h-full w-full flex-col items-center justify-center gap-2 bg-[var(--jj-bg)]/70 px-4 text-center">
    {#if post.photo}
      <ImageIcon class="h-7 w-7 text-[var(--jj-muted)]" />
    {:else}
      <Video class="h-7 w-7 text-[var(--jj-muted)]" />
    {/if}
    <span class="text-xs text-[var(--jj-muted)]">No preview</span>
  </div>
{:else}
  <img
    src={`/api/posts/thumb/${encodeURIComponent(post.id)}`}
    alt={post.title || `${post.account} post thumbnail`}
    referrerpolicy="no-referrer"
    loading="lazy"
    decoding="async"
    onerror={() => (failed = true)}
    class={['h-full w-full object-cover transition-opacity duration-200', dimmed ? 'opacity-60' : 'opacity-100']}
  />
{/if}
