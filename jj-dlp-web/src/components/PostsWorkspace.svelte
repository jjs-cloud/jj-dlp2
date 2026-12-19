<script lang="ts">
  import { onDestroy } from 'svelte';
  import AlertTriangle from '@lucide/svelte/icons/triangle-alert';
  import ArrowDownUp from '@lucide/svelte/icons/arrow-down-up';
  import CheckCheck from '@lucide/svelte/icons/check-check';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import type { PostItem, PostSection, PostsActionPayload, PostsStatusPayload } from '../lib/jjdlp-types';
  import { canStream, inSection, matchesAccount } from '../lib/jjdlp-posts';
  import Modal from './Modal.svelte';
  import PostCard from './PostCard.svelte';
  import PostFeedViewer from './PostFeedViewer.svelte';
  import PostSectionTabs from './PostSectionTabs.svelte';

  interface Props {
    status: PostsStatusPayload;
    newestFirst: boolean;
    onToggleSort: () => void;
    section: PostSection;
    onSectionChange: (section: PostSection) => void;
    selectedAccount: { siteId: number; name: string } | null;
    onSelectAccount: (acc: { siteId: number; name: string } | null) => void;
    onAction: (payload: PostsActionPayload) => Promise<void>;
  }

  let { status, newestFirst, onToggleSort, section, onSectionChange, selectedAccount, onSelectAccount, onAction }: Props = $props();

  const PAGE = 40;

  let search = $state('');
  let limit = $state(PAGE);
  let viewerPostId = $state<string | null>(null);
  let feedIds = $state.raw<string[]>([]);
  let feedOpen = $state(false);
  let deleteTarget = $state.raw<PostItem | null>(null);
  let scrollTargetId: string | null = null;

  const accountUrls = $derived.by(() => {
    const map = new Map<string, string>();
    for (const site of status.sites) {
      for (const acct of site.accounts) map.set(`${site.id}:${acct.name.toLowerCase()}`, acct.url);
    }
    return map;
  });

  const accountErrors = $derived.by(() => {
    const errs: Array<{ siteName: string; account: string; message: string }> = [];
    for (const s of status.sites) {
      for (const a of s.accounts) {
        if (a.error) errs.push({ siteName: s.name, account: a.name, message: a.error });
      }
    }
    return errs;
  });

  const visiblePosts = $derived.by(() => {
    const q = search.trim().toLowerCase();
    const list = status.posts.filter((p) => {
      if (!inSection(p, section)) return false;
      if (!matchesAccount(p, selectedAccount)) return false;
      if (q && !p.title.toLowerCase().includes(q) && !p.account.toLowerCase().includes(q)) return false;
      return true;
    });
    list.sort((a, b) => {
      const ta = a.posted_at ?? a.found_at;
      const tb = b.posted_at ?? b.found_at;
      return newestFirst ? tb - ta : ta - tb;
    });
    return list;
  });

  const shownPosts = $derived(visiblePosts.slice(0, limit));
  const noAccounts = $derived(status.sites.every((s) => s.accounts.length === 0));
  const openedIds = $derived(status.posts.filter((p) => p.opened_at !== null && !p.viewed).map((p) => p.id));

  function handleOpenPost(post: PostItem) {
    feedIds = visiblePosts.map((p) => p.id);
    viewerPostId = post.id;
    feedOpen = true;
  }

  function handleFeedActive(post: PostItem) {
    viewerPostId = post.id;
    if (!post.viewed && post.opened_at === null && canStream(post)) {
      void onAction({ action: 'set_opened', ids: [post.id] });
    }
  }

  // Marks opened posts viewed when leaving the Posts tab.
  onDestroy(() => {
    const ids = openedIds;
    if (ids.length > 0) void onAction({ action: 'set_viewed', ids, viewed: true });
  });

  // Marks opened posts viewed when switching sections.
  function handleSetSection(next: PostSection) {
    if (next !== section && openedIds.length > 0) {
      void onAction({ action: 'set_viewed', ids: openedIds, viewed: true });
    }
    onSectionChange(next);
    limit = PAGE;
  }

  function closeViewer() {
    if (viewerPostId) {
      scrollTargetId = viewerPostId;
      const idx = visiblePosts.findIndex((p) => p.id === viewerPostId);
      if (idx >= limit) limit = Math.ceil((idx + 1) / PAGE) * PAGE;
    }
    feedOpen = false;
    viewerPostId = null;
  }

  // Scrolls the grid to the post that was showing when the viewer closed.
  $effect(() => {
    void limit;
    if (feedOpen) return;
    const id = scrollTargetId;
    if (!id) return;
    scrollTargetId = null;
    const card = Array.from(document.querySelectorAll<HTMLElement>('[data-post-id]')).find((el) => el.dataset.postId === id);
    card?.scrollIntoView({ block: 'center', behavior: 'instant' });
  });

  async function confirmDelete(target: PostItem) {
    deleteTarget = null;
    if (viewerPostId === target.id) closeViewer();
    await onAction({ action: 'delete', id: target.id });
  }

  const toolbarBtn =
    'flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3.5 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap';
</script>

<div class="flex flex-col gap-5">
  <!-- Main Posts Viewport -->
  <div class="min-w-0 flex-1 space-y-4">
    <!-- Library Sections + Toolbar -->
    <div class="space-y-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <PostSectionTabs posts={status.posts} {section} account={selectedAccount} onChange={handleSetSection} />

        {#if selectedAccount}
          <button
            type="button"
            onclick={() => onSelectAccount(null)}
            class="flex min-h-[40px] items-center gap-2 rounded-lg border border-[var(--jj-accent)]/60 bg-[var(--jj-accent)]/10 px-3 text-xs font-medium text-[var(--jj-text)]"
          >
            <span>Filtered: @{selectedAccount.name}</span>
            <X class="h-3.5 w-3.5" />
          </button>
        {/if}
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <div class="relative min-w-[200px] flex-1">
          <Search class="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--jj-muted)]" />
          <input
            type="text"
            bind:value={search}
            oninput={() => (limit = PAGE)}
            placeholder="Search title or account…"
            class="min-h-[44px] w-full rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] pl-9 pr-9 text-base text-[var(--jj-text)] placeholder:text-[var(--jj-muted)]/60 focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
          />
          {#if search}
            <button
              type="button"
              onclick={() => (search = '')}
              aria-label="Clear search"
              class="absolute right-1 top-1/2 flex h-9 w-9 -translate-y-1/2 items-center justify-center rounded-md text-[var(--jj-muted)] hover:text-[var(--jj-text)]"
            >
              <X class="h-4 w-4" />
            </button>
          {/if}
        </div>

        <button type="button" onclick={onToggleSort} class={toolbarBtn}>
          <ArrowDownUp class="h-4 w-4 text-[var(--jj-accent2)]" />
          {newestFirst ? 'Newest' : 'Oldest'}
        </button>

        {#if section === 'unviewed' && visiblePosts.length > 0}
          <button
            type="button"
            onclick={() => onAction({ action: 'set_viewed', ids: visiblePosts.map((p) => p.id), viewed: true })}
            class={toolbarBtn}
          >
            <CheckCheck class="h-4 w-4 text-[var(--jj-live)]" />
            Mark all viewed
          </button>
        {/if}
      </div>
    </div>

    <!-- Account Check Errors -->
    {#if accountErrors.length > 0}
      <div class="space-y-1.5 rounded-xl border border-[var(--jj-warn)]/40 bg-[var(--jj-warn)]/10 p-3 text-xs text-[var(--jj-warn)]">
        {#each accountErrors as err (`${err.siteName}-${err.account}`)}
          <div class="flex items-start gap-2">
            <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0" />
            <span>
              <strong class="font-semibold">@{err.account}</strong> ({err.siteName}): {err.message}
            </span>
          </div>
        {/each}
      </div>
    {/if}

    <!-- Empty State or Posts Grid -->
    {#if visiblePosts.length === 0}
      <div class="flex flex-col items-center justify-center rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] px-6 py-14 text-center">
        <p class="text-base font-semibold text-[var(--jj-text)]">
          {noAccounts
            ? 'No accounts added yet'
            : section === 'unviewed'
              ? "You're all caught up"
              : section === 'viewed'
                ? 'No viewed posts yet'
                : section === 'starred'
                  ? 'No starred posts yet'
                  : 'No failed downloads'}
        </p>
        <p class="mt-1.5 max-w-md text-sm text-[var(--jj-muted)]">
          {noAccounts
            ? 'Add a TikTok, YouTube Shorts, Twitter/X, Instagram, or Snapchat account from the Accounts button above to start monitoring new posts.'
            : 'Try switching sections, clearing filters, or checking accounts now.'}
        </p>
      </div>
    {:else}
      <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
        {#each shownPosts as post (post.id)}
          <PostCard
            {post}
            accountUrl={accountUrls.get(`${post.site_id}:${post.account.toLowerCase()}`)}
            onOpen={handleOpenPost}
            onDelete={(p) => (deleteTarget = p)}
            {onAction}
          />
        {/each}
      </div>

      {#if visiblePosts.length > shownPosts.length}
        <div class="flex justify-center pt-2">
          <button
            type="button"
            onclick={() => (limit += PAGE)}
            class="min-h-[44px] rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] px-6 text-sm font-medium text-[var(--jj-text)] hover:border-[var(--jj-accent)] tabular-nums"
          >
            Show more ({visiblePosts.length - shownPosts.length} remaining)
          </button>
        </div>
      {/if}
    {/if}
  </div>

  <!-- Full-screen swipe feed -->
  {#if feedOpen && viewerPostId}
    <PostFeedViewer
      ids={feedIds}
      startId={viewerPostId}
      posts={status.posts}
      onActiveChange={handleFeedActive}
      onExit={closeViewer}
      {onAction}
    />
  {/if}

  <!-- Delete Confirmation Modal (replaces native confirm) -->
  {#if deleteTarget}
    {@const target = deleteTarget}
    <Modal onclose={() => (deleteTarget = null)} backdrop="bg-black/75">
      <h3 class="text-base font-semibold text-[var(--jj-text)]">Delete saved post?</h3>
      <p class="mt-1.5 text-sm text-[var(--jj-muted)]">
        Moves the downloaded file for <span class="text-[var(--jj-text)]">@{target.account}</span> to the recycle bin and hides this post.
      </p>
      <div class="pb-safe mt-5 flex justify-end gap-2">
        <button
          type="button"
          onclick={() => (deleteTarget = null)}
          class="min-h-[44px] rounded-lg border border-[var(--jj-border)] px-4 text-xs font-medium text-[var(--jj-text)]"
        >
          Cancel
        </button>
        <button
          type="button"
          onclick={() => void confirmDelete(target)}
          class="min-h-[44px] rounded-lg bg-[var(--jj-danger)] px-4 text-xs font-semibold text-white"
        >
          Delete file
        </button>
      </div>
    </Modal>
  {/if}
</div>
