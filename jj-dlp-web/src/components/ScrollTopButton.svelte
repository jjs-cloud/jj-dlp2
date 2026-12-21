<script lang="ts">
  import ArrowUp from '@lucide/svelte/icons/arrow-up';

  let { target }: { target: HTMLElement | undefined } = $props();

  let atTop = $state(true);

  $effect(() => {
    const el = target;
    if (!el) return;
    const update = () => (atTop = el.scrollTop <= 1);
    update();
    el.addEventListener('scroll', update, { passive: true });
    return () => el.removeEventListener('scroll', update);
  });
</script>

<!-- Sits in the bottom right corner of the scrolling area, so above the mobile bottom bar. -->
{#if !atTop}
  <button
    type="button"
    onclick={() => target?.scrollTo({ top: 0, behavior: 'instant' })}
    aria-label="Back to top"
    class="absolute bottom-3 right-4 z-30 flex h-11 w-11 items-center justify-center rounded-full border border-[var(--jj-border)] bg-[var(--jj-surface)]/95 text-[var(--jj-text)] shadow-lg backdrop-blur-md transition-colors hover:border-[var(--jj-accent)] lg:bottom-6 lg:right-6"
  >
    <ArrowUp class="h-5 w-5" />
  </button>
{/if}
