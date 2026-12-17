<script lang="ts">
  // Widget window: wires backend events to the presentational panel.
  import { onMount } from 'svelte';
  import { WIDGET_EVENT, isWidgetEvent, stateFromEvent } from '../lib/ipc';
  import type { Layout, WidgetState } from '../lib/ipc';
  import { listen, startWindowDrag, widgetAction, widgetSettled } from '../lib/bridge';
  import { resolveLocale, translator } from '../lib/i18n';
  import { SessionClock } from '../lib/time';
  import { pushLevel } from './waveform';
  import { mediaFlag } from './media.svelte';
  import Dictado from './Dictado.svelte';
  import Stage from './Stage.svelte';

  // The widget cannot read settings (least-privilege capability), so the
  // locale follows the system language.
  const t = translator(resolveLocale(null));

  let ws = $state<WidgetState | null>(null);
  let layout: Layout = $state({ grow: 'up', width: 384, showPreview: true, reduceTransparency: false });
  let levels: number[] = $state([]);
  let elapsed = $state(0);
  const clock = new SessionClock();
  const reducedMotion = mediaFlag('(prefers-reduced-motion: reduce)');

  /** Apply one raw backend payload. Exported for tests. */
  export function handle(payload: unknown): void {
    if (!isWidgetEvent(payload)) {
      if (import.meta.env.DEV) console.warn('widget: dropped malformed event', payload);
      return;
    }
    switch (payload.type) {
      case 'state': {
        const next = stateFromEvent(payload);
        if (!ws || ws.sessionId !== next.sessionId) levels = [];
        ws = next;
        clock.sync(next.elapsedMs, next.running);
        elapsed = clock.read();
        break;
      }
      case 'level':
        // Late events from a finished session are ignored.
        if (ws && payload.sessionId === ws.sessionId && ws.phase === 'recording') {
          levels = pushLevel(levels, payload.level);
        }
        break;
      case 'transcript':
        if (ws && payload.sessionId === ws.sessionId) {
          ws = { ...ws, committed: payload.committed, tentative: payload.tentative };
        }
        break;
      case 'layout': {
        const { type: _type, ...rest } = payload;
        layout = rest;
        break;
      }
    }
  }

  // Tick the visible timer only while the clock runs.
  $effect(() => {
    if (!ws?.running) return;
    const id = setInterval(() => (elapsed = clock.read()), 250);
    return () => clearInterval(id);
  });

  onMount(() => {
    document.documentElement.style.setProperty('--dpr', String(window.devicePixelRatio || 1));
    const un = listen(WIDGET_EVENT, handle);
    return () => void un.then((f) => f());
  });

  const visible = $derived(ws !== null && ws.phase !== 'idle');
</script>

{#if ws && visible}
  <Stage grow={layout.grow}>
    {#key ws.sessionId}
      <Dictado
        state={ws}
        {layout}
        {levels}
        elapsedMs={elapsed}
        {t}
        reducedMotion={reducedMotion.value}
        onAction={widgetAction}
        onSettled={widgetSettled}
        onDragStart={() => void startWindowDrag()}
      />
    {/key}
  </Stage>
{/if}
