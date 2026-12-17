<script lang="ts">
  // Positions the panel inside the transparent widget window: a 40pt margin
  // on every side holds the shadow. With grow=up the base stays fixed and the
  // panel grows upward; with grow=down it hangs from the top margin.
  import type { Snippet } from 'svelte';
  import type { Grow } from '../lib/ipc';

  let { grow, children }: { grow: Grow; children: Snippet } = $props();
</script>

<div class="stage" class:down={grow === 'down'}>
  {@render children()}
</div>

<style>
  .stage {
    position: absolute;
    inset: 40px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-end;
    pointer-events: none;
  }
  .stage.down {
    justify-content: flex-start;
  }
  .stage > :global(*) {
    pointer-events: auto;
  }
</style>
