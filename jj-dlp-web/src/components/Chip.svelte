<script lang="ts">
  let { label, color }: { label: string; color: string } = $props();
</script>

<span
  class="rounded-full border px-2 py-0.5 text-[10px] font-semibold tracking-wide whitespace-nowrap"
  style:color
  style:border-color={`color-mix(in srgb, ${color} 45%, transparent)`}
>
  {label}
</span>
