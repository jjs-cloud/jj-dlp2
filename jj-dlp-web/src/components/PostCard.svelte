<script lang="ts">
  import Download from '@lucide/svelte/icons/download';
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import ImageIcon from '@lucide/svelte/icons/image';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Star from '@lucide/svelte/icons/star';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import X from '@lucide/svelte/icons/x';
  import type { PostItem, PostsActionPayload } from '../lib/jjdlp-types';
  import { slowClock } from '../lib/jjdlp-clock.svelte';
  import { formatAgo } from '../lib/jjdlp-posts';
  import { safeHttpUrl } from '../lib/jjdlp-url';
  import PostThumbPreview from './PostThumbPreview.svelte';

  interface Props {
    post: PostItem;
    accountUrl: string | undefined;
    onOpen: (post: PostItem) => void;
    onDelete: (post: PostItem) => void;
    onFilterAccount: (post: PostItem) => void;
    onAction: (payload: PostsActionPayload) => Promise<void>;
  }

  let { post, accountUrl, onOpen, onDelete, onFilterAccount, onAction }: Props = $props();

  let deleteArmed = $state(false);

  // Disarms the Delete button after 4 seconds.
  $effect(() => {
    if (!deleteArmed) return;
    const t = setTimeout(() => (deleteArmed = false), 4000);
    return () => clearTimeout(t);
  });

  function handleDeleteClick() {
    if (!deleteArmed) {
      deleteArmed = true;
      return;
    }
    deleteArmed = false;
    onDelete(post);
  }

  function formatDuration(secs: number): string {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    const s = secs % 60;
    if (h > 0) return `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
    return `${m}:${String(s).padStart(2, '0')}`;
  }

  const seen = $derived(post.viewed || post.opened_at !== null);
  const isTiktokVideo = $derived(!post.photo && post.url.toLowerCase().includes('tiktok.com'));
  const hqLit = $derived(post.hq || post.hq_want);
  const canRequestHq = $derived(
    isTiktokVideo &&
      !hqLit &&
      (post.state === 'Remote' || post.state === 'Failed' || post.state === 'Ready' || post.state === 'Queued'),
  );
  const stateLabel = $derived(
    post.state === 'Downloading'
      ? 'Downloading…'
      : post.state === 'Queued'
        ? 'Queued'
        : post.state === 'Failed'
          ? 'Failed'
          : post.state === 'Remote'
            ? 'Not saved'
            : null,
  );
  const href = $derived(safeHttpUrl(accountUrl ?? ''));
</script>

<article
  data-post-id={post.id}
  class="flex flex-col overflow-hidden rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-2.5 transition-colors hover:border-[var(--jj-accent)]/50"
>
  <!-- Thumbnail trigger -->
  <div class="relative aspect-[3/4] w-full overflow-hidden rounded-xl bg-black">
    <button
      type="button"
      onclick={() => onOpen(post)}
      disabled={post.state === 'Downloading'}
      class="block h-full w-full text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--jj-accent)]"
    >
      <PostThumbPreview {post} dimmed={seen} />
    </button>

    {#if stateLabel}
      <span
        class={[
          'pointer-events-none absolute left-2 top-2 rounded-md bg-black/75 px-2 py-0.5 text-[11px] font-medium',
          post.state === 'Failed'
            ? 'text-[var(--jj-danger)]'
            : post.state === 'Downloading'
              ? 'text-[var(--jj-accent2)]'
              : post.state === 'Remote'
                ? 'text-[var(--jj-warn)]'
                : 'text-white/90',
        ]}
      >
        {stateLabel}
      </span>
    {/if}

    {#if post.state === 'Remote' || post.state === 'Failed'}
      <button
        type="button"
        onclick={() => onAction({ action: 'dismiss', id: post.id })}
        aria-label={`Dismiss ${post.title || post.id}`}
        class="absolute right-2 top-2 flex h-9 w-9 items-center justify-center rounded-lg bg-black/75 text-white/90 transition-colors hover:bg-[var(--jj-danger)]"
      >
        <X class="h-4 w-4" />
      </button>
    {/if}

    {#if post.photo}
      <span class="pointer-events-none absolute bottom-2 left-2 flex items-center gap-1 rounded-md bg-black/75 px-2 py-0.5 text-[11px] text-white/90">
        <ImageIcon class="h-3 w-3" />
        Photo
      </span>
    {/if}

    {#if post.duration !== null}
      <span class="pointer-events-none absolute bottom-2 right-2 rounded-md bg-black/75 px-2 py-0.5 font-mono text-[11px] text-white tabular-nums">
        {formatDuration(post.duration)}
      </span>
    {/if}
  </div>

  <!-- Unboxed Metadata Row -->
  <div class="mt-2.5 flex items-center justify-between gap-2 px-1 text-xs text-[var(--jj-muted)]">
    <div class="flex min-w-0 items-center gap-1.5">
      <button type="button" onclick={() => onFilterAccount(post)} class="truncate font-medium text-[var(--jj-accent2)] hover:underline">
        @{post.account}
      </button>
      <span aria-hidden="true">·</span>
      {#if href}
        <a {href} target="_blank" rel="noopener noreferrer" class="truncate hover:text-[var(--jj-text)] hover:underline">{post.site_name}</a>
      {:else}
        <span class="truncate">{post.site_name}</span>
      {/if}
      <span aria-hidden="true">·</span>
      <span class="shrink-0 tabular-nums">{formatAgo(post.posted_at ?? post.found_at, slowClock.now)}</span>
    </div>

    {#if isTiktokVideo}
      <button
        type="button"
        disabled={!canRequestHq}
        onclick={() => onAction({ action: 'download_hq', id: post.id })}
        title={hqLit ? 'TikTok HQ resolved or queued' : 'Resolve HQ via tikwm'}
        class={[
          'shrink-0 font-mono text-xs font-semibold',
          hqLit ? 'text-[var(--jj-live)]' : 'text-[var(--jj-muted)]/60 hover:text-[var(--jj-text)]',
        ]}
      >
        HQ
      </button>
    {/if}
  </div>

  <!-- Caption -->
  <p class="mt-1.5 line-clamp-2 min-h-[2.5rem] px-1 text-sm leading-snug text-[var(--jj-text)]">
    {post.title || '(no caption)'}
  </p>

  {#if post.state === 'Failed' && post.error}
    <p class="mt-1 line-clamp-2 px-1 text-xs text-[var(--jj-danger)]">{post.error}</p>
  {/if}

  <!-- Action Grid (Touch-Friendly) -->
  <div class="mt-3 space-y-1.5">
    <div class="grid grid-cols-2 gap-1.5">
      <button
        type="button"
        onclick={() => onOpen(post)}
        class="flex min-h-[42px] items-center justify-center gap-1.5 rounded-lg bg-[var(--jj-accent)] px-2 text-xs font-semibold text-[#060913] transition-opacity hover:opacity-90 whitespace-nowrap"
      >
        <Sparkles class="h-3.5 w-3.5" />
        Open
      </button>
      <button
        type="button"
        onclick={() => onAction({ action: 'set_viewed', ids: [post.id], viewed: !seen })}
        class="flex min-h-[42px] items-center justify-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface-hi)] px-2 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
      >
        {#if seen}<EyeOff class="h-3.5 w-3.5" />{:else}<Eye class="h-3.5 w-3.5" />{/if}
        {seen ? 'Unview' : 'Viewed'}
      </button>
    </div>

    <div class="grid grid-cols-2 gap-1.5">
      <button
        type="button"
        onclick={() => onAction({ action: 'set_starred', id: post.id, starred: !post.starred })}
        aria-label={post.starred ? 'Unstar post' : 'Star post'}
        class={[
          'flex min-h-[42px] items-center justify-center gap-1 rounded-lg border px-2 text-xs font-medium transition-colors whitespace-nowrap',
          post.starred
            ? 'border-[var(--jj-accent)] bg-[var(--jj-accent)]/15 text-[var(--jj-accent)]'
            : 'border-[var(--jj-border)] bg-[var(--jj-bg)]/40 text-[var(--jj-muted)] hover:text-[var(--jj-text)]',
        ]}
      >
        <Star class={['h-3.5 w-3.5', post.starred && 'fill-current']} />
        <span>{post.starred ? 'Starred' : 'Star'}</span>
      </button>

      {#if post.state === 'Ready'}
        <button
          type="button"
          onclick={handleDeleteClick}
          onblur={() => (deleteArmed = false)}
          class={[
            'flex min-h-[42px] items-center justify-center gap-1 rounded-lg border px-2 text-xs font-medium transition-colors whitespace-nowrap',
            deleteArmed
              ? 'border-[var(--jj-danger)] bg-[var(--jj-danger)] font-semibold text-white hover:opacity-90'
              : 'border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 text-[var(--jj-danger)] hover:bg-[var(--jj-danger)]/20',
          ]}
        >
          <Trash2 class="h-3.5 w-3.5" />
          {deleteArmed ? 'Delete?' : 'Delete'}
        </button>
      {/if}

      {#if post.state === 'Remote' || post.state === 'Failed'}
        <button
          type="button"
          onclick={() => onAction({ action: 'download', id: post.id })}
          class="flex min-h-[42px] items-center justify-center gap-1 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/40 px-2 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap"
        >
          {#if post.state === 'Failed'}<RotateCcw class="h-3.5 w-3.5" />{:else}<Download class="h-3.5 w-3.5" />{/if}
          {post.state === 'Failed' ? 'Retry' : 'Save'}
        </button>
      {/if}

      {#if post.state === 'Queued' || post.state === 'Downloading'}
        <button
          type="button"
          onclick={() => onAction({ action: 'cancel_download', id: post.id })}
          class="flex min-h-[42px] items-center justify-center gap-1 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/40 px-2 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-warn)] whitespace-nowrap"
        >
          <X class="h-3.5 w-3.5" />
          Cancel
        </button>
      {/if}
    </div>
  </div>
</article>
