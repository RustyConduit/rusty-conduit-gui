<script lang="ts">
  import type { CardSort } from "../cardSort.svelte";

  interface Props {
    sort: CardSort;
    index: number;
    /** What the card is, for screen readers. */
    label: string;
    disabled?: boolean;
  }

  let { sort, index, label, disabled = false }: Props = $props();
</script>

<button
  type="button"
  class="icon drag-handle"
  aria-label={`Reorder ${label}; drag or press Alt+Up / Alt+Down`}
  title="Drag to reorder (or Alt+↑ / Alt+↓)"
  disabled={disabled || sort.count < 2}
  onpointerdown={(e) => sort.start(e, index)}
  onpointermove={(e) => sort.drag(e)}
  onpointerup={() => sort.end(true)}
  onpointercancel={() => sort.end(false)}
  onkeydown={(e) => void sort.keydown(e, index)}
>⋮⋮</button>
