<script lang="ts">
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import Star from '@lucide/svelte/icons/star';
  import type { PostItem } from '../lib/jjdlp-types';
  import { slowClock } from '../lib/jjdlp-clock.svelte';
  import { formatAgo } from '../lib/jjdlp-posts';
  import { safeHttpUrl } from '../lib/jjdlp-url';
  import PostThumbPreview from './PostThumbPreview.svelte';

  interface Props {
    post: PostItem;
    accountUrl: string | undefined;
    onRestore: (post: PostItem) => void;
    onFilterAccount: (post: PostItem) => void;
  }

  let { post, accountUrl, onRestore, onFilterAccount }: Props = $props();

  const profileHref = $derived(safeHttpUrl(accountUrl ?? ''));
  const href = $derived(safeHttpUrl(post.url));
  const btn = 'flex min-h-[42px] items-center justify-center gap-1.5 rounded-lg px-2 text-xs font-medium whitespace-nowrap';
</script>

<article data-post-id={post.id} class="flex flex-col overflow-hidden rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-2.5">
  <div class="relative aspect-[3/4] w-full overflow-hidden rounded-xl bg-black">
    <PostThumbPreview {post} dimmed={false} />
  </div>

  <p class="mt-2.5 truncate px-1 text-xs text-[var(--jj-muted)]">
    <button type="button" onclick={() => onFilterAccount(post)} class="font-medium text-[var(--jj-accent2)] hover:underline">@{post.account}</button>
    ·
    {#if profileHref}
      <a href={profileHref} target="_blank" rel="noopener noreferrer" class="hover:text-[var(--jj-text)] hover:underline">{post.site_name}</a>
    {:else}
      {post.site_name}
    {/if}
    · {formatAgo(post.posted_at ?? post.found_at, slowClock.now)}
  </p>
  <p class="mt-1.5 line-clamp-2 min-h-[2.5rem] px-1 text-sm leading-snug text-[var(--jj-text)]">{post.title || '(no caption)'}</p>

  <div class="mt-3 space-y-1.5">
    {#if post.can_restore}
      <button type="button" onclick={() => onRestore(post)} class={[btn, 'w-full bg-[var(--jj-accent)] font-semibold text-[#060913] hover:opacity-90']}>
        <Star class="h-3.5 w-3.5" />
        Restore and star
      </button>
    {/if}
    {#if href}
      <a {href} target="_blank" rel="noopener noreferrer" class={[btn, 'border border-[var(--jj-border)] text-[var(--jj-text)] hover:border-[var(--jj-accent)]']}>
        <ExternalLink class="h-3.5 w-3.5" />
        Page
      </a>
    {/if}
  </div>
</article>
