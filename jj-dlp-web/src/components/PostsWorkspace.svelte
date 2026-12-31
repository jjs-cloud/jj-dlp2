<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import AlertTriangle from '@lucide/svelte/icons/triangle-alert';
  import ArrowDownUp from '@lucide/svelte/icons/arrow-down-up';
  import CheckCheck from '@lucide/svelte/icons/check-check';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import type { PostItem, PostSection, PostsActionPayload, PostsStatusPayload } from '../lib/jjdlp-types';
  import { canStream, inSection, matchesAccount } from '../lib/jjdlp-posts';
  import DismissedCard from './DismissedCard.svelte';
  import PostCard from './PostCard.svelte';
  import PostFeedViewer from './PostFeedViewer.svelte';
  import PostSectionTabs from './PostSectionTabs.svelte';

  interface Props {
    status: PostsStatusPayload;
    initialSearch: string;
    newestFirst: boolean;
    onToggleSort: () => void;
    section: PostSection;
    onSectionChange: (section: PostSection) => void;
    selectedAccount: { siteId: number; name: string } | null;
    onSelectAccount: (acc: { siteId: number; name: string } | null) => void;
    onAction: (payload: PostsActionPayload) => Promise<void>;
  }

  let { status, initialSearch, newestFirst, onToggleSort, section, onSectionChange, selectedAccount, onSelectAccount, onAction }: Props = $props();

  const PAGE = 40;
  // The host's DISMISSED_KEEP_DAYS.
  const DISMISSED_KEEP_DAYS = 30;

  let search = $state(untrack(() => initialSearch));
  let limit = $state(PAGE);
  let viewerPostId = $state<string | null>(null);
  let feedIds = $state.raw<string[]>([]);
  let feedOpen = $state(false);
  let scrollTargetId: string | null = null;
  let rootEl = $state<HTMLDivElement>();
  // Fetched only while the Dismissed filter is open; null while loading.
  let dismissedPosts = $state.raw<PostItem[] | null>(null);

  const dismissedTotal = $derived((status.dismissed ?? []).reduce((n, d) => n + d.count, 0));
  const dismissedCount = $derived(
    (status.dismissed ?? [])
      .filter((d) => !selectedAccount || (d.site_id === selectedAccount.siteId && d.account.toLowerCase() === selectedAccount.name.toLowerCase()))
      .reduce((n, d) => n + d.count, 0),
  );

  // Refetches when the number of dismissed posts changes.
  $effect(() => {
    void dismissedTotal;
    if (section !== 'dismissed') {
      dismissedPosts = null;
      return;
    }
    const controller = new AbortController();
    void fetch('/api/posts/dismissed', { cache: 'no-store', credentials: 'same-origin', signal: controller.signal })
      .then((res) => (res.ok ? res.json() : Promise.reject(new Error(`HTTP ${res.status}`))))
      .then((data: { posts: PostItem[] }) => (dismissedPosts = data.posts))
      .catch(() => {
        if (!controller.signal.aborted) dismissedPosts = [];
      });
    return () => controller.abort();
  });

  function scrollToTop() {
    rootEl?.closest('.overflow-y-auto')?.scrollTo({ top: 0, behavior: 'instant' });
  }

  function viewDismissed() {
    handleSetSection('dismissed');
    scrollToTop();
  }

  // Keeps the section and search, narrows the list to the post's account and goes to the top.
  function filterAccount(post: PostItem) {
    onSelectAccount({ siteId: post.site_id, name: post.account });
    limit = PAGE;
    scrollToTop();
  }

  function restorePost(target: PostItem) {
    dismissedPosts = dismissedPosts?.filter((p) => p.id !== target.id) ?? null;
    void onAction({ action: 'restore_star', id: target.id });
  }

  const accountUrls = $derived.by(() => {
    const map = new Map<string, string>();
    for (const site of status.sites) {
      for (const acct of site.accounts) map.set(`${site.id}:${acct.name.toLowerCase()}`, acct.url);
    }
    return map;
  });

  function accountUrl(post: PostItem): string | undefined {
    return accountUrls.get(`${post.site_id}:${post.account.toLowerCase()}`);
  }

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
    const dismissed = section === 'dismissed';
    const list = (dismissed ? (dismissedPosts ?? []) : status.posts).filter((p) => {
      if (!inSection(p, section)) return false;
      if (!matchesAccount(p, selectedAccount)) return false;
      if (q && !p.title.toLowerCase().includes(q) && !p.account.toLowerCase().includes(q)) return false;
      return true;
    });
    list.sort((a, b) => {
      const ta = dismissed ? (a.dismissed_at ?? 0) : (a.posted_at ?? a.found_at);
      const tb = dismissed ? (b.dismissed_at ?? 0) : (b.posted_at ?? b.found_at);
      return newestFirst ? tb - ta : ta - tb;
    });
    return list;
  });

  const shownPosts = $derived(visiblePosts.slice(0, limit));
  const noAccounts = $derived(status.sites.every((s) => s.accounts.length === 0));
  const openedIds = $derived(status.posts.filter((p) => p.opened_at !== null && !p.viewed).map((p) => p.id));

  // "Mark all viewed" takes two taps: the first one only arms the button.
  const canMarkAll = $derived(section === 'unviewed' && visiblePosts.length > 0);
  let confirmAll = $state(false);
  let markAllBtn = $state<HTMLButtonElement>();

  $effect(() => {
    if (!canMarkAll) confirmAll = false;
  });

  // While armed, the button disarms after 4 seconds, like the post cards' Delete button. A tap anywhere
  // else disarms it too and still does what it normally does. A click (not a pointer event) leaves
  // scrolling alone, and arrives after the tap has found its target, so the button shrinking cannot
  // move another control out from under the finger.
  $effect(() => {
    if (!confirmAll) return;
    const timer = setTimeout(() => (confirmAll = false), 4000);
    const disarm = (e: MouseEvent) => {
      if (!markAllBtn?.contains(e.target as Node)) confirmAll = false;
    };
    // iOS Safari only sends clicks from plain page areas when an ancestor has a pointer cursor.
    const cursor = document.body.style.cursor;
    document.body.style.cursor = 'pointer';
    window.addEventListener('click', disarm, true);
    return () => {
      clearTimeout(timer);
      document.body.style.cursor = cursor;
      window.removeEventListener('click', disarm, true);
    };
  });

  function handleMarkAll() {
    if (!confirmAll) {
      confirmAll = true;
      return;
    }
    confirmAll = false;
    void onAction({ action: 'set_viewed', ids: visiblePosts.map((p) => p.id), viewed: true });
  }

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

  // Marks opened posts viewed when leaving the Posts tab. The Dismissed filter does not outlive the list.
  onDestroy(() => {
    if (section === 'dismissed') onSectionChange('unviewed');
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

  // Unlike closeViewer, this goes to the top of the filtered list, not back to the post.
  function filterFromViewer(post: PostItem) {
    feedOpen = false;
    viewerPostId = null;
    filterAccount(post);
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

  async function deletePost(target: PostItem) {
    if (viewerPostId === target.id) closeViewer();
    await onAction({ action: 'delete', id: target.id });
  }

  const toolbarBtn =
    'flex min-h-[44px] items-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3.5 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] whitespace-nowrap';
</script>

<div bind:this={rootEl} class="flex flex-col gap-5">
  <!-- Main Posts Viewport -->
  <div class="min-w-0 flex-1 space-y-4">
    <!-- Library Sections + Toolbar -->
    <div class="space-y-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <PostSectionTabs posts={status.posts} {section} account={selectedAccount} onChange={handleSetSection} {dismissedCount} />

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

      <div class="flex items-center gap-2">
        <div class="relative min-w-0 flex-1">
          <Search class="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--jj-muted)]" />
          <input
            type="text"
            bind:value={search}
            oninput={() => (limit = PAGE)}
            placeholder="Search title or account…"
            class="min-h-[44px] w-full rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] pl-9 {search && !confirmAll ? 'pr-9' : 'pr-3'} text-base text-[var(--jj-text)] placeholder:text-[var(--jj-muted)]/60 focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
          />
          {#if search && !confirmAll}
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

        <button type="button" onclick={onToggleSort} class={[toolbarBtn, 'shrink-0']}>
          <ArrowDownUp class="h-4 w-4 text-[var(--jj-accent2)]" />
          {newestFirst ? 'Newest' : 'Oldest'}
        </button>

        {#if canMarkAll}
          <button
            bind:this={markAllBtn}
            type="button"
            onclick={handleMarkAll}
            aria-label={confirmAll ? undefined : 'Mark all viewed'}
            class={[toolbarBtn, 'min-w-[44px] shrink-0 justify-center']}
          >
            <CheckCheck class="h-4 w-4 shrink-0 text-[var(--jj-live)]" />
            {#if confirmAll}Mark all viewed?{/if}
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

    {#if section === 'dismissed'}
      <p class="text-xs text-[var(--jj-muted)]">Removed {DISMISSED_KEEP_DAYS} days after dismissal, once no longer listed.</p>
    {/if}

    <!-- Empty State or Posts Grid -->
    {#if visiblePosts.length === 0}
      <div class="flex flex-col items-center justify-center rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] px-6 py-14 text-center">
        <p class="text-base font-semibold text-[var(--jj-text)]">
          {section === 'dismissed'
            ? dismissedPosts === null ? 'Loading…' : 'No dismissed posts'
            : noAccounts
            ? 'No accounts added yet'
            : section === 'unviewed'
              ? "You're all caught up"
              : section === 'viewed'
                ? 'No viewed posts yet'
                : section === 'starred'
                  ? 'No starred posts yet'
                  : 'No failed downloads'}
        </p>
        {#if noAccounts}
          <p class="mt-1.5 max-w-md text-sm text-[var(--jj-muted)]">
            Add an account from the Accounts tab to start monitoring for new posts.
          </p>
        {/if}
      </div>
    {:else}
      <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
        {#each shownPosts as post (post.id)}
          {#if section === 'dismissed'}
            <DismissedCard {post} accountUrl={accountUrl(post)} onRestore={restorePost} onFilterAccount={filterAccount} />
          {:else}
          <PostCard
            {post}
            accountUrl={accountUrl(post)}
            onOpen={handleOpenPost}
            onDelete={(p) => void deletePost(p)}
            onFilterAccount={filterAccount}
            {onAction}
          />
          {/if}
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

    {#if section !== 'unviewed' && section !== 'dismissed' && dismissedCount > 0}
      <div class="flex justify-center">
        <button type="button" onclick={viewDismissed} class="min-h-[44px] px-4 text-xs text-[var(--jj-muted)] underline underline-offset-4 hover:text-[var(--jj-text)]">
          View dismissed posts
        </button>
      </div>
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
      {accountUrl}
      onFilterAccount={filterFromViewer}
      {onAction}
    />
  {/if}
</div>
