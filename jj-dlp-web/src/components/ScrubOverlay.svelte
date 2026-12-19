<script lang="ts">
  import ChevronsLeft from '@lucide/svelte/icons/chevrons-left';
  import ChevronsRight from '@lucide/svelte/icons/chevrons-right';

  // Pill showing the pending double-tap scrub total, placed on the side being tapped.
  let { total }: { total: number | null } = $props();

  const position = $derived(
    total !== null && total > 0 ? 'right-[12%]' : total !== null && total < 0 ? 'left-[12%]' : 'left-1/2 -translate-x-1/2',
  );
</script>

{#if total !== null}
  <div class={['pointer-events-none absolute top-1/2 -translate-y-1/2', position]}>
    <div class="flex items-center gap-1 rounded-full bg-black/60 px-4 py-2 text-sm font-semibold tabular-nums text-white backdrop-blur-sm">
      {#if total < 0}<ChevronsLeft class="h-5 w-5" />{/if}
      <span>{`${total > 0 ? '+' : ''}${total}s`}</span>
      {#if total > 0}<ChevronsRight class="h-5 w-5" />{/if}
    </div>
  </div>
{/if}
