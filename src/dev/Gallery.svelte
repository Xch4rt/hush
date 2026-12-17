<script lang="ts">
  // Dev-only gallery of every Dictado state over a dark terminal and a light
  // window. `?state=<name>` isolates one panel (used by Playwright);
  // `?frozen=1` disables every animation for deterministic screenshots.
  import Dictado from '../widget/Dictado.svelte';
  import Stage from '../widget/Stage.svelte';
  import { resolveLocale, translator } from '../lib/i18n';
  import type { WidgetAction } from '../lib/ipc';
  import { FIXTURES, findFixture } from './fixtures';
  import type { Fixture } from './fixtures';

  const params = new URLSearchParams(location.search);
  const frozen = params.get('frozen') === '1';
  const only = params.get('state');
  const t = translator(resolveLocale(params.get('lang')));
  const single = only ? findFixture(only) : undefined;
  let lastAction = $state('—');
  const log = (a: WidgetAction) => (lastAction = a);
  document.documentElement.style.setProperty('--dpr', String(window.devicePixelRatio || 1));
</script>

{#snippet panel(fx: Fixture)}
  <div class="window">
    <Stage grow={fx.layout.grow}>
      <Dictado
        state={fx.state}
        layout={fx.layout}
        levels={fx.levels}
        elapsedMs={fx.state.elapsedMs}
        {t}
        frozen={frozen}
        reducedMotion={fx.reducedMotion ?? false}
        autoExit={false}
        onAction={log}
      />
    </Stage>
  </div>
{/snippet}

{#if only}
  <main class="single terminal" class:frozen>
    {#if single}
      {@render panel(single)}
    {:else}
      <p class="missing">Unknown state “{only}”</p>
    {/if}
  </main>
{:else}
  <main class="gallery" class:frozen>
    <header>
      <h1>Dictado · {FIXTURES.length} states</h1>
      <p>Last action: <code>{lastAction}</code> · <a href="?frozen=1">frozen</a></p>
    </header>
    {#each FIXTURES as fx (fx.name)}
      <section>
        <h2><a href="?state={fx.name}">{fx.name}</a></h2>
        <div class="pair">
          <div class="terminal">
            <pre>✓ 12 tests passed
› Ask a follow-up ▌</pre>
            {@render panel(fx)}
          </div>
          <div class="light">{@render panel(fx)}</div>
        </div>
      </section>
    {/each}
  </main>
{/if}

<style>
  :global(body) {
    margin: 0;
    background: #121217;
    color: #e8e6f0;
    font-family: -apple-system, BlinkMacSystemFont, system-ui, sans-serif;
  }
  .frozen :global(*) {
    animation: none !important;
    transition: none !important;
  }
  .window {
    position: relative;
    width: 464px;
    height: 234px;
  }
  .single {
    width: 464px;
    height: 234px;
  }
  .terminal {
    position: relative;
    background: #1c1c24;
  }
  .light {
    background: linear-gradient(#f2f1f6, #e4e3ea);
  }
  .gallery {
    padding: 24px;
  }
  header h1 {
    font-size: 20px;
    margin: 0 0 4px;
  }
  header a,
  h2 a {
    color: #c4b5fd;
  }
  section h2 {
    font-size: 13px;
    font-weight: 600;
    margin: 20px 0 8px;
  }
  .pair {
    display: flex;
    gap: 16px;
  }
  .pair > div {
    border-radius: 12px;
    overflow: hidden;
  }
  pre {
    position: absolute;
    margin: 0;
    left: 24px;
    top: 18px;
    font: 15px/1.7 ui-monospace, 'SF Mono', Menlo, monospace;
    color: #d6d4e0;
  }
  .missing {
    padding: 20px;
  }
</style>
