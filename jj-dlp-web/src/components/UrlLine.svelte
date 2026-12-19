<script lang="ts">
  import { safeHttpUrl } from '../lib/jjdlp-url';

  let { url, color }: { url: string; color: string } = $props();

  const parts = $derived.by(() => {
    try {
      const u = new URL(url);
      return { head: `${u.protocol}//`, host: u.host, tail: `${u.pathname === '/' ? '' : u.pathname}${u.search}` };
    } catch {
      return { head: '', host: url, tail: '' };
    }
  });
  const href = $derived(safeHttpUrl(url));
</script>

{#snippet body()}
  <span>{parts.head}</span>
  <span style:color>{parts.host}</span>
  <span>{parts.tail}</span>
{/snippet}

{#if href}
  <a {href} target="_blank" rel="noopener noreferrer" class="truncate text-[var(--jj-muted)] hover:underline">
    {@render body()}
  </a>
{:else}
  <span class="truncate text-[var(--jj-muted)]">{@render body()}</span>
{/if}
