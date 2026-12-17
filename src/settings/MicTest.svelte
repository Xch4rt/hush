<script lang="ts">
  // Input device picker + explicit level test. Capture starts only when the
  // user presses "Test level" and always stops when this component unmounts.
  import { onDestroy } from 'svelte';
  import { invoke } from '../lib/bridge';
  import { store } from './store.svelte';

  const t = $derived(store.t);
  let testing = $state(false);
  let failed = $state(false);
  let shown = $state(0);

  // Smooth decay so the meter doesn't flicker at 30 Hz.
  $effect(() => {
    const target = testing ? Math.sqrt(Math.min(1, store.micLevel)) : 0;
    shown = Math.max(target, shown * 0.6);
  });

  async function toggle() {
    failed = false;
    if (testing) {
      testing = false;
      await invoke('mic_test_stop').catch(() => {});
      return;
    }
    try {
      await invoke('mic_test_start');
      testing = true;
    } catch {
      failed = true;
      await store.refreshStatus().catch(() => {});
    }
  }

  async function pick(e: Event) {
    const value = (e.currentTarget as HTMLSelectElement).value;
    const wasTesting = testing;
    if (wasTesting) await invoke('mic_test_stop').catch(() => {});
    testing = false;
    await store.update((s) => (s.inputDevice = value === '' ? null : value));
    if (wasTesting) await toggle();
  }

  async function requestMic() {
    await invoke('request_permission', { kind: 'microphone' }).catch(() => {});
    await store.refreshStatus().catch(() => {});
  }

  onDestroy(() => {
    if (testing) void invoke('mic_test_stop').catch(() => {});
  });

  const mic = $derived(store.status?.microphone ?? 'notDetermined');
</script>

<div class="group">
  <div class="row">
    <label for="input-device">{t('a.device')}</label>
    <select id="input-device" value={store.settings?.inputDevice ?? ''} onchange={pick}>
      <option value="">{t('a.systemDefault')}</option>
      {#each store.inputs as d (d.id)}
        <option value={d.id}>{d.name}{d.isDefault ? ` ${t('a.default')}` : ''}</option>
      {/each}
    </select>
  </div>
  <div class="row">
    <span class="label" class:ok={mic === 'granted'} class:error={mic === 'denied' || mic === 'restricted'}>
      {t(`p.mic.${mic}`)}
    </span>
    {#if mic !== 'granted'}
      <button type="button" onclick={requestMic}>
        {mic === 'notDetermined' ? t('p.mic.request') : t('p.mic.openSettings')}
      </button>
      <button type="button" onclick={() => store.refreshStatus()}>{t('p.retry')}</button>
    {/if}
  </div>
  <div class="row">
    <button type="button" class:primary={!testing} onclick={toggle} disabled={mic !== 'granted'} aria-pressed={testing}>
      {testing ? t('a.stopTest') : t('a.test')}
    </button>
    <progress class="meter" max="1" value={shown} aria-label={t('a.meter')}></progress>
  </div>
  {#if testing}
    <div class="row small"><span class="rec" aria-hidden="true"></span>{t('a.capturing')}</div>
  {/if}
  {#if failed}
    <div class="row small error" role="alert">{t('a.testFailed')}</div>
  {/if}
</div>

<style>
  .rec {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--danger);
  }
</style>
