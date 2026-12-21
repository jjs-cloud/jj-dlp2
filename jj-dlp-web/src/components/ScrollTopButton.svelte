<script lang="ts">
  import ArrowUp from '@lucide/svelte/icons/arrow-up';

  let atTop = $state(window.scrollY <= 1);

  const update = () => (atTop = window.scrollY <= 1);
</script>

<svelte:window onscroll={update} />

<!-- Sits above the mobile bottom bar, and in the corner on wide screens. -->
{#if !atTop}
  <button
    type="button"
    onclick={() => window.scrollTo({ top: 0, behavior: 'instant' })}
    aria-label="Back to top"
    class="fixed bottom-[calc(4rem+0.75rem)] right-4 z-30 flex h-11 w-11 items-center justify-center rounded-full border border-[var(--jj-border)] bg-[var(--jj-surface)]/95 text-[var(--jj-text)] shadow-lg backdrop-blur-md transition-colors hover:border-[var(--jj-accent)] lg:bottom-6 lg:right-6"
  >
    <ArrowUp class="h-5 w-5" />
  </button>
{/if}
