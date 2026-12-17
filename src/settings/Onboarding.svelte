<script lang="ts">
  // First run: welcome → microphone → accessibility → model → rehearsal → done.
  import { invoke } from '../lib/bridge';
  import { prettyShortcut } from '../lib/shortcuts';
  import MicTest from './MicTest.svelte';
  import ModelManager from './ModelManager.svelte';
  import { store } from './store.svelte';

  const STEPS = ['welcome', 'mic', 'ax', 'model', 'rehearsal', 'done'] as const;
  let step = $state(0);
  const t = $derived(store.t);
  const name = $derived(STEPS[step] ?? 'welcome');
  const keys = $derived({
    start: prettyShortcut(store.settings?.shortcuts.start ?? 'Alt+Space', store.locale),
    finish: prettyShortcut(store.settings?.shortcuts.finish ?? 'Alt+Enter', store.locale),
  });

  // Accessibility: poll while this step is visible (the user grants it in
  // System Settings, which doesn't notify us).
  $effect(() => {
    if (name !== 'ax') return;
    const id = setInterval(() => void store.refreshStatus().catch(() => {}), 2000);
    return () => clearInterval(id);
  });

  // Rehearsal: insert the dictated text at the textarea's caret.
  let area: HTMLTextAreaElement | undefined = $state();
  let practice = $state('');
  $effect(() =>
    store.onRehearsal((text) => {
      const el = area;
      if (!el) return;
      const start = el.selectionStart ?? practice.length;
      const end = el.selectionEnd ?? start;
      practice = practice.slice(0, start) + text + practice.slice(end);
      queueMicrotask(() => el.setSelectionRange(start + text.length, start + text.length));
    }),
  );

  async function requestAx() {
    await invoke('request_permission', { kind: 'accessibility' }).catch(() => {});
    await store.refreshStatus().catch(() => {});
  }

  async function finish() {
    await invoke('finish_onboarding').catch(() => {});
    await store.reloadSettings();
  }

  let heading: HTMLHeadingElement | undefined = $state();
  function go(delta: number) {
    step = Math.min(STEPS.length - 1, Math.max(0, step + delta));
    queueMicrotask(() => heading?.focus());
  }
</script>

<main class="onboarding">
  <p class="muted small">{t('s.step', { n: step + 1, total: STEPS.length })}</p>
  {#key name}
    <section>
      {#if name === 'welcome'}
        <h1 bind:this={heading} tabindex="-1">{t('o.welcome.title')}</h1>
        <p>{t('o.welcome.body')}</p>
        <ul class="promise">
          <li>{t('o.welcome.p1')}</li>
          <li>{t('o.welcome.p2')}</li>
          <li>{t('o.welcome.p3')}</li>
        </ul>
      {:else if name === 'mic'}
        <h1 bind:this={heading} tabindex="-1">{t('o.mic.title')}</h1>
        <p>{t('o.mic.body')}</p>
        <MicTest />
      {:else if name === 'ax'}
        <h1 bind:this={heading} tabindex="-1">{t('o.ax.title')}</h1>
        <p>{t('o.ax.body')}</p>
        <div class="group">
          <div class="row">
            <span class="label" class:ok={store.status?.accessibility} role="status">
              {store.status?.accessibility ? t('o.ax.granted') : t('o.ax.missing')}
            </span>
            {#if !store.status?.accessibility}
              <button type="button" class="primary" onclick={requestAx}>{t('o.ax.request')}</button>
              <button type="button" onclick={() => store.refreshStatus()}>{t('o.ax.recheck')}</button>
            {/if}
          </div>
        </div>
        <p class="muted small">{t('o.ax.fallback')}</p>
      {:else if name === 'model'}
        <h1 bind:this={heading} tabindex="-1">{t('o.model.title')}</h1>
        <p>{t('o.model.body')}</p>
        <ModelManager />
      {:else if name === 'rehearsal'}
        <h1 bind:this={heading} tabindex="-1">{t('o.rehearsal.title')}</h1>
        <p>{t('o.rehearsal.body', keys)}</p>
        <textarea bind:this={area} bind:value={practice} placeholder={t('o.rehearsal.placeholder')} aria-label={t('o.rehearsal.title')}
        ></textarea>
      {:else}
        <h1 bind:this={heading} tabindex="-1">{t('o.done.title')}</h1>
        <p>{t('o.done.body', keys)}</p>
      {/if}
    </section>
  {/key}

  <footer>
    {#if step > 0}
      <button type="button" onclick={() => go(-1)}>{t('s.back')}</button>
    {/if}
    <span class="grow"></span>
    {#if name === 'ax' || name === 'model' || name === 'rehearsal'}
      <button type="button" class="link" onclick={() => go(1)}>{t('s.skip')}</button>
    {/if}
    {#if name === 'done'}
      <button type="button" class="primary" onclick={finish}>{t('o.done.finish')}</button>
    {:else}
      <button type="button" class="primary" onclick={() => go(1)}>
        {name === 'welcome' ? t('o.welcome.start') : t('s.next')}
      </button>
    {/if}
  </footer>
</main>

<style>
  .onboarding {
    display: flex;
    flex-direction: column;
    max-width: 560px;
    min-height: 100vh;
    box-sizing: border-box;
    margin: 0 auto;
    padding: 32px 32px 20px;
  }
  section {
    flex: 1;
  }
  h1:focus {
    outline: none;
  }
  .promise {
    padding-left: 18px;
    line-height: 1.7;
  }
  footer {
    display: flex;
    gap: 10px;
    align-items: center;
    padding-top: 16px;
  }
  .grow {
    flex: 1;
  }
</style>
