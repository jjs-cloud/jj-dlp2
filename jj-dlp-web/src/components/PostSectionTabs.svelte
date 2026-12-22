<script lang="ts">
  import type { PostItem, PostSection } from '../lib/jjdlp-types';
  import { countSection, type AccountRef } from '../lib/jjdlp-posts';

  interface Props {
    posts: PostItem[];
    section: PostSection;
    account: AccountRef | null;
    onChange: (next: PostSection) => void;
    dismissedCount: number;
  }

  let { posts, section, account, onChange, dismissedCount }: Props = $props();

  const failed = $derived(countSection(posts, 'failed', account));
  const items = $derived<Array<{ key: PostSection; label: string; count: number }>>([
    { key: 'unviewed', label: 'Unviewed', count: countSection(posts, 'unviewed', account) },
    { key: 'viewed', label: 'Viewed', count: countSection(posts, 'viewed', account) },
    { key: 'starred', label: 'Starred', count: countSection(posts, 'starred', account) },
    ...(section === 'dismissed' ? [{ key: 'dismissed' as const, label: 'Dismissed', count: dismissedCount }] : []),
    ...(failed > 0 || section === 'failed' ? [{ key: 'failed' as const, label: 'Failed', count: failed }] : []),
  ]);
</script>

<!-- Unviewed / Viewed / Starred (and Failed when present) filter bar. -->
<div class="flex w-full items-center gap-1 overflow-x-auto rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-1 sm:w-auto">
  {#each items as item (item.key)}
    {const active = $derived(section === item.key)}
    <button
      type="button"
      onclick={() => onChange(item.key)}
      class={[
        'flex min-h-[40px] flex-1 items-center justify-center gap-1.5 rounded-lg px-3 text-xs font-medium transition-colors whitespace-nowrap sm:flex-initial',
        active ? 'bg-[var(--jj-accent)] text-[#060913]' : 'text-[var(--jj-muted)] hover:text-[var(--jj-text)]',
      ]}
    >
      <span>{item.label}</span>
      <span class={['font-mono tabular-nums', active ? 'text-[#060913]/80' : 'text-[var(--jj-muted)]']}>{item.count}</span>
    </button>
  {/each}
</div>
