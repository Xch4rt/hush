<script lang="ts">
  // Accelerator text field with a key-capture recorder. On a rejected value
  // the backend keeps the old shortcut and we show its error inline.
  import { accelerator } from '../lib/shortcuts';
  import type { Shortcuts } from '../lib/ipc';
  import { store } from './store.svelte';

  let { field, label }: { field: keyof Shortcuts; label: string } = $props();

  const t = $derived(store.t);
  const saved = $derived(store.settings?.shortcuts[field] ?? '');
  // Writable derived: follows the saved value, editable locally.
  let draft = $derived(saved);
  let recording = $state(false);
  let error: string | null = $state(null);

  async function commit(value: string) {
    recording = false;
    const v = value.trim();
    if (!v || v === saved) {
      draft = saved;
      return;
    }
    const ok = await store.update((s) => (s.shortcuts[field] = v));
    if (ok) {
      error = null;
      return;
    }
    const e = store.saveError;
    error = !e
      ? t('k.invalid')
      : e.field === 'duplicate'
        ? t('k.duplicate', { message: e.message })
        : e.message === 'invalid'
          ? t('k.invalid')
          : t('k.conflict', { message: e.message });
    draft = saved;
  }

  function onKey(e: KeyboardEvent) {
    if (!recording) {
      if (e.key === 'Enter') void commit(draft);
      return;
    }
    e.preventDefault();
    const acc = accelerator(e);
    if (acc) void commit(acc);
  }
</script>

<div class="row">
  <label for="sc-{field}">{label}</label>
  <input
    id="sc-{field}"
    type="text"
    spellcheck="false"
    autocomplete="off"
    bind:value={draft}
    readonly={recording}
    placeholder={recording ? t('k.recording') : ''}
    aria-invalid={error !== null}
    aria-describedby={error ? `sc-${field}-err` : undefined}
    onkeydown={onKey}
    onblur={() => !recording && commit(draft)}
  />
  <button
    type="button"
    aria-pressed={recording}
    onclick={(e) => {
      recording = !recording;
      if (recording) {
        draft = '';
        (e.currentTarget.previousElementSibling as HTMLInputElement | null)?.focus();
      } else draft = saved;
    }}
  >
    {recording ? t('m.cancel') : t('k.record')}
  </button>
</div>
{#if error}
  <div class="row small error" id="sc-{field}-err" role="alert">{error}</div>
{/if}

<style>
  input {
    width: 150px;
    font-family: ui-monospace, 'SF Mono', Menlo, monospace;
  }
</style>
