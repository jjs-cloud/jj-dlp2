<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import type { Method } from '../lib/jjdlp-hls.svelte';

  interface Props {
    /** The kind of media in words; shown at the top of the menu. */
    label: string | null;
    muted: boolean;
    onToggleMute: () => void;
    /** Whether the next item starts when this one ends. Omit to hide the option. */
    autoAdvance?: boolean;
    onToggleAutoAdvance?: () => void;
    /** The method in use, or null while it is not known yet. */
    method: Method | null;
    canCopy: boolean;
    onChoose: (method: Method) => void;
    class?: string;
  }

  let { label, muted, onToggleMute, autoAdvance, onToggleAutoAdvance, method, canCopy, onChoose, class: className = '' }: Props = $props();

  let open = $state(false);

  const pick = (next: Method) => {
    onChoose(next);
    open = false;
  };
</script>

{#snippet row(text: string, checked: boolean, disabled: boolean, onSelect: () => void)}
  <button
    type="button"
    role="menuitem"
    {disabled}
    onclick={onSelect}
    class="flex w-full items-center justify-between px-4 py-2.5 text-left hover:bg-white/10 disabled:opacity-40"
  >
    <span>{text}</span>
    {#if checked}<Check class="h-4 w-4" />{/if}
  </button>
{/snippet}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class={['pointer-events-auto', className]}
  onpointerdown={(e) => e.stopPropagation()}
  onpointerup={(e) => e.stopPropagation()}
  onclick={(e) => e.stopPropagation()}
>
  <button
    type="button"
    aria-label="Media options"
    aria-expanded={open}
    onclick={() => (open = !open)}
    class="flex h-12 w-12 items-center justify-center rounded-full bg-black/55 text-white"
  >
    <Ellipsis class="h-6 w-6" />
  </button>
  {#if open}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="fixed inset-0 z-40" onclick={() => (open = false)}></div>
    <div role="menu" class="absolute right-0 top-full z-50 mt-2 w-64 overflow-hidden rounded-xl bg-neutral-900/95 py-1 text-sm text-white shadow-xl backdrop-blur">
      {#if label}<div class="break-words px-4 py-2 text-xs text-white/60">{label}</div>{/if}
      {@render row('Mute', muted, false, () => {
        onToggleMute();
        open = false;
      })}
      {#if onToggleAutoAdvance}
        {@render row('Auto-advance', autoAdvance === true, false, () => {
          onToggleAutoAdvance();
          open = false;
        })}
      {/if}
      <div class="my-1 h-px bg-white/10"></div>
      {@render row('Direct', method === 'direct', method === null, () => pick('direct'))}
      {@render row('HLS Copy', method === 'copy', method === null || !canCopy, () => pick('copy'))}
      {@render row('HLS Encode', method === 'encode', method === null, () => pick('encode'))}
    </div>
  {/if}
</div>
