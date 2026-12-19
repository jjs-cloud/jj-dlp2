<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fade, fly } from 'svelte/transition';

  interface Props {
    onclose: () => void;
    size?: 'sm' | 'md';
    rise?: number;
    backdrop?: string;
    children: Snippet;
  }

  let { onclose, size = 'sm', rise = 16, backdrop = 'bg-black/70', children }: Props = $props();

  const SIZES = { sm: 'sm:max-w-sm', md: 'sm:max-w-md' };
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  transition:fade|global={{ duration: 150 }}
  onclick={onclose}
  class={['fixed inset-0 z-50 flex items-end justify-center backdrop-blur-sm sm:items-center sm:p-4', backdrop]}
>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    transition:fly|global={{ y: rise, duration: 160 }}
    onclick={(e) => e.stopPropagation()}
    class={[
      'w-full rounded-t-2xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-5 text-[var(--jj-text)] sm:rounded-2xl',
      SIZES[size],
    ]}
  >
    {@render children()}
  </div>
</div>
