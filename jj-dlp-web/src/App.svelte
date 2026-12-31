<script lang="ts">
  import { fly } from 'svelte/transition';
  import FileText from '@lucide/svelte/icons/file-text';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import Layers from '@lucide/svelte/icons/layers';
  import Radio from '@lucide/svelte/icons/radio';
  import Settings from '@lucide/svelte/icons/settings';
  import AccountsPanel from './components/AccountsPanel.svelte';
  import FilesPanel from './components/FilesPanel.svelte';
  import LivestreamsPanel from './components/LivestreamsPanel.svelte';
  import LogsPanel from './components/LogsPanel.svelte';
  import PostsWorkspace from './components/PostsWorkspace.svelte';
  import ScrollTopButton from './components/ScrollTopButton.svelte';
  import SettingsWebUiView from './components/SettingsWebUiView.svelte';
  import { share } from './lib/jjdlp-share';
  import { applyPending, unconfirmed, type Pending } from './lib/jjdlp-pending';
  import { applySkinAttribute, connectionSettings, saveConnectionSettings } from './lib/jjdlp-storage.svelte';
  import type {
    ConnectionHealth,
    ConnectionSettings,
    PostSection,
    PostsActionPayload,
    PostsStatusPayload,
  } from './lib/jjdlp-types';

  type NavTab = 'livestreams' | 'posts' | 'accounts' | 'files' | 'logs' | 'settings';
  type PollOutcome = 'connected' | 'retry' | 'auth_error';

  const EMPTY_STATUS: PostsStatusPayload = {
    generated_at: 0,
    all_paused: false,
    sites: [],
    add_options: [],
    posts: [],
    notices: [],
    log: [],
  };

  function isValidPostsStatus(value: unknown): value is PostsStatusPayload {
    if (!value || typeof value !== 'object') return false;
    const v = value as Record<string, unknown>;
    return Array.isArray(v.sites) && Array.isArray(v.posts);
  }

  const settings = $derived(connectionSettings.value);

  let activeTab = $state<NavTab>('posts');
  let status = $state.raw<PostsStatusPayload>(EMPTY_STATUS);

  // How long a dismiss or delete may stay unreported before the post is shown as the host has it.
  const PENDING_MS = 15_000;

  let pending = $state.raw<Pending>(new Set());
  // The status the pages show: the host's, with pending dismisses and deletes already applied.
  const shown = $derived(applyPending(status, pending));

  let health = $state<ConnectionHealth>('connecting');
  let statusDetail = $state('');
  let toast = $state<{ text: string; ok: boolean } | null>(null);
  let section = $state<PostSection>('unviewed');
  let selectedAccount = $state.raw<{ siteId: number; name: string } | null>(null);
  let busyKey = $state<string | null>(null);
  // The text Feed's search box starts with. Only an account found by a post title sets it.
  let feedSearch = $state('');

  let toastTimer: ReturnType<typeof setTimeout> | null = null;

  // Only this element scrolls, never the page: iOS can leave fixed elements misplaced after its keyboard closes.
  let scroller = $state<HTMLDivElement>();
  let typing = $state(false);

  const NOT_TYPED = ['button', 'checkbox', 'color', 'file', 'radio', 'range', 'reset', 'submit'];

  /** True for a field that brings up an on-screen keyboard. */
  function isTextField(el: EventTarget | null): boolean {
    return el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && !NOT_TYPED.includes(el.type));
  }

  // The bottom bar is hidden while typing. After the keyboard closes, any shift iOS left on the page is undone.
  function handleFocusOut() {
    setTimeout(() => {
      typing = isTextField(document.activeElement);
      if (!typing) window.scrollTo(0, 0);
    }, 100);
  }

  // A focused field that is removed with its tab may not report losing focus.
  $effect(() => {
    void activeTab;
    typing = isTextField(document.activeElement);
  });

  $effect(() => {
    applySkinAttribute(settings.skin);
  });

  // Coming to Posts from another tab starts on Feed with the Unviewed list.
  function openTab(key: NavTab) {
    if (key === 'posts' && navActive !== 'posts') section = 'unviewed';
    feedSearch = '';
    activeTab = key;
  }

  function showToast(text: string, ok = true) {
    toast = { text, ok };
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), 4000);
  }

  async function fetchStatus(): Promise<PollOutcome> {
    if (health !== 'connected') health = 'connecting';
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 5000);

    try {
      const res = await fetch('/api/posts/status', {
        method: 'GET',
        cache: 'no-store',
        credentials: 'same-origin',
        signal: controller.signal,
      });

      if (res.status === 401) {
        health = 'auth_error';
        statusDetail = 'Authentication required — reload page to sign in';
        return 'auth_error';
      }

      const contentType = res.headers.get('content-type') || '';
      if (!res.ok || !contentType.includes('application/json')) {
        health = 'unreachable';
        statusDetail = res.status === 404 ? 'jj-dlp host API not found on this origin' : `Host returned HTTP ${res.status}`;
        return 'retry';
      }

      const data = (await res.json()) as unknown;
      if (!isValidPostsStatus(data)) {
        health = 'unreachable';
        statusDetail = 'Unexpected response from jj-dlp host';
        return 'retry';
      }

      status = share(status, data);
      pending = unconfirmed(pending, status);
      health = 'connected';
      statusDetail = '';
      return 'connected';
    } catch (err) {
      health = 'unreachable';
      statusDetail = err instanceof Error && err.name === 'AbortError' ? 'Timed out waiting for jj-dlp host' : 'Network request failed';
      return 'retry';
    } finally {
      clearTimeout(timer);
    }
  }

  // Polls the host; restarts (with an immediate fetch) when the refresh rate changes.
  $effect(() => {
    void settings.pollSecs;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | null = null;

    const loop = (delayMs: number) => {
      timer = setTimeout(async () => {
        if (cancelled) return;
        const outcome = await fetchStatus();
        if (cancelled) return;
        if (outcome === 'connected' || outcome === 'retry') loop(connectionSettings.value.pollSecs * 1000);
      }, delayMs);
    };

    loop(0);

    return () => {
      cancelled = true;
      if (timer) clearTimeout(timer);
    };
  });

  function handleSaveSettings(next: ConnectionSettings) {
    saveConnectionSettings(next);
    applySkinAttribute(next.skin);
  }

  function setPending(id: string, hidden: boolean) {
    const next = new Set(pending);
    if (hidden) next.add(id);
    else next.delete(id);
    pending = next;
  }

  async function handleAction(payload: PostsActionPayload): Promise<void> {
    busyKey = payload.action;
    const optimisticId = payload.action === 'dismiss' || payload.action === 'delete' ? payload.id : null;
    if (optimisticId) setPending(optimisticId, true);
    let accepted = false;
    try {
      const res = await fetch('/api/posts/action', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        credentials: 'same-origin',
        body: JSON.stringify(payload),
      });
      const json = (await res.json().catch(() => ({}))) as { ok?: boolean; message?: string; error?: string };
      if (res.status === 401) {
        health = 'auth_error';
        showToast('Session expired — reload page to sign in', false);
        return;
      }
      if (!res.ok || !json.ok) {
        showToast(json.error || `Action failed (HTTP ${res.status})`, false);
        return;
      }
      accepted = true;
      if (payload.action !== 'set_opened') showToast(json.message || 'Done', true);
      await fetchStatus();
    } catch {
      showToast('Failed to reach jj-dlp host', false);
    } finally {
      busyKey = null;
      if (optimisticId) {
        // A refused request brings the post back at once. An accepted one can still fail on the host
        // (a locked file, for one), so it is checked again after a while.
        if (!accepted) setPending(optimisticId, false);
        else setTimeout(() => void fetchStatus().then(() => setPending(optimisticId, false)), PENDING_MS);
      }
    }
  }

  function handleLiveAuthError() {
    health = 'auth_error';
    statusDetail = 'Authentication required — reload page to sign in';
  }

  async function testConnection() {
    const outcome = await fetchStatus();
    if (outcome === 'connected') showToast('Connected to jj-dlp host', true);
    else if (outcome === 'auth_error') showToast('Sign-in required', false);
    else showToast('jj-dlp host not reachable on this origin', false);
  }

  const unviewedTotal = $derived(shown.posts.filter((p) => p.state !== 'Removed' && !p.viewed).length);

  const connectionLabel = $derived(
    health === 'connected' ? 'Connected' : health === 'auth_error' ? 'Auth required' : health === 'connecting' ? 'Connecting…' : 'Unreachable',
  );

  const connectionColor = $derived(
    health === 'connected' ? 'var(--jj-live)' : health === 'auth_error' || health === 'connecting' ? 'var(--jj-warn)' : 'var(--jj-danger)',
  );

  const navItems = $derived<Array<{ key: NavTab; label: string; icon: typeof Layers; badge?: number }>>([
    { key: 'posts', label: 'Posts', icon: Layers, badge: unviewedTotal },
    { key: 'livestreams', label: 'Livestreams', icon: Radio },
    { key: 'files', label: 'Files', icon: FolderOpen },
    { key: 'logs', label: 'Log', icon: FileText },
    { key: 'settings', label: 'Settings', icon: Settings },
  ]);

  const navActive = $derived<NavTab>(activeTab === 'accounts' ? 'posts' : activeTab);
  const feedSection = $derived(activeTab === 'posts' || activeTab === 'accounts');

  const FEED_TABS = [
    { key: 'posts', label: 'Feed' },
    { key: 'accounts', label: 'Accounts' },
  ] as const;
</script>

<svelte:document onfocusin={(e) => (typing = isTextField(e.target))} onfocusout={handleFocusOut} />

<div class="flex h-dvh flex-col overflow-hidden lg:flex-row">
  <!-- Desktop Left Sidebar -->
  <aside class="hidden lg:sticky lg:top-0 lg:flex lg:h-dvh lg:w-60 lg:shrink-0 lg:flex-col lg:border-r lg:border-[var(--jj-border)] lg:bg-[var(--jj-surface)]/80 lg:p-4">
    <div class="px-2 py-1">
      <span class="font-display text-lg font-bold tracking-tight text-[var(--jj-text)]">jj-dlp</span>
    </div>

    <nav class="mt-6 flex-1 space-y-1.5" aria-label="Main navigation">
      {#each navItems as item (item.key)}
        {const Icon = $derived(item.icon)}
        {const active = $derived(navActive === item.key)}
        <button
          type="button"
          onclick={() => openTab(item.key)}
          class={[
            'flex min-h-[44px] w-full items-center justify-between rounded-xl px-3 text-sm font-medium transition-colors whitespace-nowrap',
            active
              ? 'bg-[var(--jj-accent)] text-[#060913] font-semibold'
              : 'text-[var(--jj-muted)] hover:bg-[var(--jj-surface-hi)] hover:text-[var(--jj-text)]',
          ]}
        >
          <span class="flex items-center gap-2.5">
            <Icon class="h-4 w-4" />
            {item.label}
          </span>
          {#if typeof item.badge === 'number' && item.badge > 0}
            <span class={['font-mono text-xs tabular-nums', active ? 'text-[#060913]/80' : 'text-[var(--jj-accent2)]']}>
              {item.badge}
            </span>
          {/if}
        </button>
      {/each}
    </nav>

    <div class="border-t border-[var(--jj-border)] pt-3">
      <button
        type="button"
        onclick={() => (activeTab = 'settings')}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-xs transition-colors hover:bg-[var(--jj-surface-hi)]"
      >
        <span class="h-2 w-2 shrink-0 rounded-full" style:background-color={connectionColor} aria-hidden="true"></span>
        <span class="truncate font-mono text-[var(--jj-muted)]">{connectionLabel}</span>
      </button>
    </div>
  </aside>

  <!-- Main Shell Column -->
  <div class="relative flex min-h-0 min-w-0 flex-1 flex-col">
    <div bind:this={scroller} class="min-h-0 flex-1 overflow-y-auto overscroll-contain">
      <!-- Sticky Header: Feed/Accounts switch on those pages, page title elsewhere -->
      <header class="sticky top-0 z-30 border-b border-[var(--jj-border)] bg-[var(--jj-bg)]/90 backdrop-blur-md">
        <div class="mx-auto flex h-[52px] w-full max-w-7xl items-center px-4 lg:h-16 lg:px-8">
          {#if feedSection}
            <div class="mx-auto grid w-full max-w-2xl grid-cols-2 gap-2" role="group" aria-label="Feed or Accounts">
              {#each FEED_TABS as item (item.key)}
                {const active = $derived(activeTab === item.key)}
                <button
                  type="button"
                  aria-pressed={active}
                  onclick={() => {
                    feedSearch = '';
                    activeTab = item.key;
                  }}
                  class={[
                    'min-h-[40px] rounded-lg border px-3 text-sm transition-colors whitespace-nowrap',
                    active
                      ? 'border-[var(--jj-accent)] bg-[var(--jj-accent)] font-semibold text-[#060913]'
                      : 'border-[var(--jj-border)] bg-[var(--jj-surface)] font-medium text-[var(--jj-text)] hover:border-[var(--jj-accent)]',
                  ]}
                >
                  {item.label}
                </button>
              {/each}
            </div>
          {:else}
            <div class="flex min-w-0 items-center gap-3">
              <span class="font-display text-base font-bold text-[var(--jj-text)] whitespace-nowrap lg:hidden">jj-dlp</span>
              <span class="hidden text-base font-semibold text-[var(--jj-text)] lg:inline">
                {activeTab === 'livestreams' ? 'Livestreams' : activeTab === 'files' ? 'Files' : activeTab === 'logs' ? 'Engine' : 'Settings · Web UI'}
              </span>
              <span class="flex items-center gap-1.5 text-xs text-[var(--jj-muted)] lg:hidden">
                <span class="h-2 w-2 rounded-full" style:background-color={connectionColor} aria-hidden="true"></span>
                <span class="truncate">{health === 'connected' ? 'Live' : health}</span>
              </span>
            </div>
          {/if}
        </div>
      </header>

      <!-- Inline Toast Banner -->
      {#if toast}
        <div transition:fly={{ y: -8, duration: 150 }} class="mx-4 mt-3 lg:mx-8">
          <div
            class={[
              'rounded-xl border px-4 py-2.5 text-xs font-medium',
              toast.ok
                ? 'border-[var(--jj-live)]/40 bg-[var(--jj-live)]/10 text-[var(--jj-live)]'
                : 'border-[var(--jj-danger)]/40 bg-[var(--jj-danger)]/10 text-[var(--jj-danger)]',
            ]}
          >
            {toast.text}
          </div>
        </div>
      {/if}

      <!-- Active Page Content -->
      <main class={['mx-auto w-full max-w-7xl flex-1 p-4 lg:p-8', feedSection && 'pb-20 lg:pb-20']}>
        {#if activeTab === 'livestreams'}
          <LivestreamsPanel pollSecs={settings.pollSecs} onToast={showToast} onAuthError={handleLiveAuthError} />
        {:else if activeTab === 'posts'}
          <div class="mx-auto max-w-2xl">
            <PostsWorkspace
              status={shown}
              newestFirst={settings.newestFirst}
              onToggleSort={() => handleSaveSettings({ ...settings, newestFirst: !settings.newestFirst })}
              {section}
              onSectionChange={(s) => (section = s)}
              {selectedAccount}
              onSelectAccount={(acc) => (selectedAccount = acc)}
              initialSearch={feedSearch}
              onAction={handleAction}
            />
          </div>
        {:else if activeTab === 'accounts'}
          <div class="mx-auto max-w-2xl">
            <AccountsPanel
              status={shown}
              {section}
              onSectionChange={(s) => (section = s)}
              {selectedAccount}
              onSelectAccount={(acc, search = '') => {
                selectedAccount = acc;
                feedSearch = search;
                activeTab = 'posts';
              }}
              onAction={handleAction}
              {busyKey}
            />
          </div>
        {:else if activeTab === 'files'}
          <FilesPanel onAuthError={handleLiveAuthError} />
        {:else if activeTab === 'logs'}
          <LogsPanel lines={status.log} levels={status.log_levels} />
        {:else}
          <SettingsWebUiView {settings} {health} {statusDetail} onSaveSettings={handleSaveSettings} onTestConnection={testConnection} />
        {/if}
      </main>
    </div>

    {#if feedSection}
      <ScrollTopButton target={scroller} />
    {/if}
  </div>

  <!-- Mobile Bottom Navigation Bar (64px, safe area included) -->
  <nav
    aria-label="Mobile navigation"
    class={[
      'pb-safe z-40 h-16 shrink-0 grid-cols-5 border-t border-[var(--jj-border)] bg-[var(--jj-bg)]/95 backdrop-blur-md lg:hidden',
      typing ? 'hidden' : 'grid',
    ]}
  >
    {#each navItems as item (item.key)}
      {const Icon = $derived(item.icon)}
      {const active = $derived(navActive === item.key)}
      <button
        type="button"
        onclick={() => openTab(item.key)}
        class={[
          'relative flex min-h-[44px] flex-col items-center justify-center gap-0.5 transition-colors',
          active ? 'text-[var(--jj-accent)]' : 'text-[var(--jj-muted)]',
        ]}
      >
        <div class="relative">
          <Icon class="h-5 w-5" />
          {#if typeof item.badge === 'number' && item.badge > 0}
            <span class="absolute -right-2.5 -top-1 rounded-full bg-[var(--jj-accent)] px-1 font-mono text-[10px] font-bold text-[#060913] tabular-nums">
              {item.badge > 99 ? '99+' : item.badge}
            </span>
          {/if}
        </div>
        <span class="text-[11px] font-medium tracking-tight">{item.label}</span>
      </button>
    {/each}
  </nav>
</div>
