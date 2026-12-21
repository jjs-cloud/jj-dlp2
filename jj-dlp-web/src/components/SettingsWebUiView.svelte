<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import Copy from '@lucide/svelte/icons/copy';
  import LogIn from '@lucide/svelte/icons/log-in';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Wifi from '@lucide/svelte/icons/wifi';
  import { THEME_LABELS } from '../lib/jjdlp-types';
  import type { ConnectionHealth, ConnectionSettings, ThemeKind } from '../lib/jjdlp-types';

  interface Props {
    settings: ConnectionSettings;
    health: ConnectionHealth;
    statusDetail: string;
    onSaveSettings: (next: ConnectionSettings) => void;
    onTestConnection: () => Promise<void>;
  }

  let { settings, health, statusDetail, onSaveSettings, onTestConnection }: Props = $props();

  let copied = $state(false);
  let testing = $state(false);

  const hostOrigin = window.location.origin;
  const buildTime = new Date(__BUILD_TIME__).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'medium' });
  const skins = Object.keys(THEME_LABELS) as ThemeKind[];

  const statusMeta = $derived.by(() => {
    switch (health) {
      case 'connected':
        return { color: 'var(--jj-live)', label: 'Connected to jj-dlp host' };
      case 'connecting':
        return { color: 'var(--jj-accent2)', label: 'Connecting to jj-dlp host…' };
      case 'auth_error':
        return { color: 'var(--jj-warn)', label: statusDetail || 'Sign-in required (reload page to authenticate)' };
      case 'unreachable':
        return { color: 'var(--jj-danger)', label: statusDetail || 'Could not reach jj-dlp host' };
    }
  });

  async function handleCopyAddress() {
    if (!hostOrigin) return;
    try {
      await navigator.clipboard.writeText(hostOrigin);
      copied = true;
      setTimeout(() => (copied = false), 1800);
    } catch {
      // Ignore clipboard failure
    }
  }

  async function handleCheckHost() {
    testing = true;
    try {
      await onTestConnection();
    } finally {
      testing = false;
    }
  }
</script>

<div class="mx-auto max-w-3xl space-y-6">
  <!-- Connection card -->
  <section class="rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-5 sm:p-6">
    <div class="flex flex-wrap items-start justify-between gap-3">
      <div>
        <h2 class="text-base font-semibold tracking-wide text-[var(--jj-text)]">jj-dlp</h2>
        <p class="mt-1 text-xs font-medium text-[var(--jj-warn)]">The Web UI is intended to be used on your local network only.</p>
      </div>
      <Wifi class="h-5 w-5 text-[var(--jj-accent)]" />
    </div>

    <p class="mt-2.5 text-sm text-[var(--jj-muted)]">
      Served directly by jj-dlp on your PC over Wi-Fi. Authentication uses the browser sign-in prompt and session cookie managed by jj-dlp.
    </p>

    <!-- Live Status Row -->
    <div class="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--jj-border)]/80 bg-[var(--jj-bg)]/45 px-4 py-3">
      <div class="flex min-w-0 items-center gap-2.5 text-sm">
        <span class="h-2.5 w-2.5 shrink-0 rounded-full" style:background-color={statusMeta.color} aria-hidden="true"></span>
        <span class="truncate" style:color={statusMeta.color}>{statusMeta.label}</span>
      </div>

      <div class="flex items-center gap-2">
        {#if health === 'auth_error'}
          <button
            type="button"
            onclick={() => window.location.reload()}
            class="flex min-h-[38px] items-center gap-1.5 rounded-lg bg-[var(--jj-warn)] px-3 text-xs font-semibold text-[#060913] whitespace-nowrap"
          >
            <LogIn class="h-3.5 w-3.5" />
            Sign in
          </button>
        {/if}
        <button
          type="button"
          onclick={handleCheckHost}
          disabled={testing}
          class="flex min-h-[38px] items-center gap-1.5 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] transition-colors hover:border-[var(--jj-accent)] disabled:opacity-40 whitespace-nowrap"
        >
          <RefreshCw class={['h-3.5 w-3.5', testing && 'animate-spin']} />
          Check host
        </button>
      </div>
    </div>

    <!-- Address + Copy Row -->
    {#if hostOrigin}
      <div class="mt-4 flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-3">
        <span class="w-28 shrink-0 text-xs font-medium text-[var(--jj-muted)]">Address</span>
        <div class="flex min-w-0 flex-1 items-center justify-between gap-2 rounded-lg border border-[var(--jj-border)]/80 bg-[var(--jj-bg)]/50 px-3 py-2">
          <span class="truncate font-mono text-sm text-[var(--jj-accent2)] tabular-nums">{hostOrigin}</span>
          <button
            type="button"
            onclick={handleCopyAddress}
            class="flex min-h-[36px] shrink-0 items-center gap-1.5 rounded-md border border-[var(--jj-border)] bg-[var(--jj-surface)] px-3 text-xs font-medium text-[var(--jj-text)] hover:border-[var(--jj-accent)]"
          >
            {#if copied}<Check class="h-3.5 w-3.5 text-[var(--jj-live)]" />{:else}<Copy class="h-3.5 w-3.5" />{/if}
            {copied ? 'Copied' : 'Copy'}
          </button>
        </div>
      </div>
    {/if}

    <!-- Refresh Rate -->
    <div class="mt-4 flex flex-col gap-1.5 sm:flex-row sm:items-center sm:gap-3">
      <label for="jj-poll" class="w-28 shrink-0 text-xs font-medium text-[var(--jj-muted)]">Refresh Rate</label>
      <select
        id="jj-poll"
        value={String(settings.pollSecs)}
        onchange={(e) => onSaveSettings({ ...settings, pollSecs: Number(e.currentTarget.value) || 5 })}
        class="min-h-[44px] w-40 rounded-lg border border-[var(--jj-border)] bg-[var(--jj-bg)]/70 px-3 text-base text-[var(--jj-text)] focus:border-[var(--jj-accent)] focus:outline-none sm:text-sm"
      >
        <option value="3">Every 3s</option>
        <option value="5">Every 5s</option>
        <option value="10">Every 10s</option>
        <option value="15">Every 15s</option>
      </select>
    </div>

    <!-- Build time -->
    <div class="mt-4 flex flex-col gap-1.5 sm:flex-row sm:items-center sm:gap-3">
      <span class="w-28 shrink-0 text-xs font-medium text-[var(--jj-muted)]">Build date</span>
      <span class="font-mono text-sm text-[var(--jj-muted)] tabular-nums">{buildTime}</span>
    </div>
  </section>

  <!-- Theme & Display Preferences -->
  <section class="rounded-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-5 sm:p-6">
    <h2 class="text-base font-semibold text-[var(--jj-text)]">Appearance</h2>
    <p class="mt-1 text-sm text-[var(--jj-muted)]">Match your jj-dlp desktop theme across phone and browser sessions.</p>

    <div class="mt-4 grid grid-cols-2 gap-2.5 sm:grid-cols-4">
      {#each skins as skin (skin)}
        {const active = $derived(settings.skin === skin)}
        <button
          type="button"
          onclick={() => onSaveSettings({ ...settings, skin })}
          class={[
            'min-h-[48px] rounded-xl border px-3 py-2 text-left text-xs font-medium transition-colors',
            active
              ? 'border-[var(--jj-accent)] bg-[var(--jj-accent)]/15 text-[var(--jj-text)]'
              : 'border-[var(--jj-border)] bg-[var(--jj-bg)]/40 text-[var(--jj-muted)] hover:text-[var(--jj-text)]',
          ]}
        >
          {THEME_LABELS[skin]}
        </button>
      {/each}
    </div>
  </section>
</div>
