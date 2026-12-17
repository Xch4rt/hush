<script lang="ts">
  import { onMount } from 'svelte';
  import { inTauri } from '../lib/bridge';
  import Onboarding from './Onboarding.svelte';
  import Preferences from './Preferences.svelte';
  import { store } from './store.svelte';

  onMount(() => {
    void store.init();
    return () => store.dispose();
  });

  $effect(() => {
    document.documentElement.lang = store.locale;
    document.title = store.t('s.title');
  });
</script>

{#if store.settings}
  {#if store.settings.onboardingDone}
    <Preferences />
  {:else}
    <Onboarding />
  {/if}
{:else}
  <p class="loading muted" role="status">
    {store.loadError && inTauri() ? store.t('s.error', { message: store.loadError }) : store.t('s.loading')}
  </p>
{/if}

<style>
  .loading {
    padding: 24px;
  }
</style>
