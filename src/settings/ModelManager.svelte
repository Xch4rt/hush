<script lang="ts">
  // Model catalogue (download with progress/cancel, import) and, in
  // preferences, the installed list with active selection and deletion.
  import { store } from './store.svelte';

  let { advanced = false }: { advanced?: boolean } = $props();

  const t = $derived(store.t);
  const mb = (n: number) => Math.round(n / 1_000_000);
  const m = $derived(store.models);
  const installedIds = $derived(new Set(m?.installed.map((i) => i.catalogueId).filter(Boolean)));

  function pct(id: string): number {
    const p = store.progress[id];
    return p && p.total > 0 ? Math.floor((100 * p.received) / p.total) : 0;
  }

  async function remove(file: string) {
    if (confirm(t('m.deleteConfirm', { file }))) await store.deleteModel(file);
  }
</script>

{#if m}
  {#if advanced}
    <h2>{t('m.installed')}</h2>
    <div class="group" role="radiogroup" aria-label={t('m.installed')}>
      {#each m.installed as inst (inst.file)}
        <div class="row">
          <input
            type="radio"
            name="active-model"
            id="model-{inst.file}"
            checked={m.active === inst.file}
            disabled={!inst.intact}
            onchange={() => store.update((s) => (s.model = inst.file)).then(() => store.refreshModels())}
          />
          <label for="model-{inst.file}">
            {m.catalogue.find((c) => c.id === inst.catalogueId)?.label ?? inst.file}
            <span class="muted small">· {t('m.size', { mb: mb(inst.size) })}</span>
            {#if !inst.catalogueId}<span class="badge">{t('m.imported')}</span>{/if}
            {#if !inst.intact}<span class="error small">{t('m.damaged')}</span>{/if}
          </label>
          {#if m.active === inst.file}<span class="badge">{t('m.active')}</span>{/if}
          <button type="button" onclick={() => remove(inst.file)}>{t('m.delete')}</button>
        </div>
      {:else}
        <div class="row muted">{t('m.none')}</div>
      {/each}
    </div>
  {/if}

  <h2>{t('m.catalogue')}</h2>
  <div class="group">
    {#each m.catalogue as spec (spec.id)}
      {@const downloading = spec.id in store.progress || m.downloading.includes(spec.id)}
      <div class="row model">
        <div class="label">
          <div>
            <strong>{spec.label}</strong>
            {#if spec.recommended}<span class="badge">{t('m.recommended')}</span>{/if}
            {#if installedIds.has(spec.id)}<span class="badge ok">{t('m.installedBadge')}</span>{/if}
          </div>
          <div class="muted small">
            {t('m.size', { mb: mb(spec.size) })} · {t('m.license', { license: spec.license })}
          </div>
          <div class="small">{store.locale === 'es' ? spec.noteEs : spec.noteEn}</div>
          {#if downloading}
            {@const p = store.progress[spec.id]}
            <progress class="meter" max="100" value={pct(spec.id)} aria-label={spec.label}></progress>
            <div class="muted small" aria-live="polite">
              {t('m.progress', { pct: pct(spec.id), received: mb(p?.received ?? 0), total: mb(p?.total || spec.size) })}
            </div>
          {/if}
          {#if store.downloadErrors[spec.id]}
            <div class="error small" role="alert">{t('m.failed', { error: store.downloadErrors[spec.id] ?? '' })}</div>
          {/if}
        </div>
        {#if downloading}
          <button type="button" onclick={() => store.cancelDownload(spec.id)}>{t('m.cancel')}</button>
        {:else if !installedIds.has(spec.id)}
          <button type="button" class:primary={spec.recommended} onclick={() => store.download(spec.id)}>
            {t('m.download')}
          </button>
        {/if}
      </div>
    {/each}
  </div>
  <p class="muted small">{t('m.source', { source: m.source, revision: m.revision.slice(0, 10) })}</p>
  <p>
    <button type="button" onclick={() => store.importModel()}>{t('m.import')}</button>
    {#if store.downloadErrors.import}<span class="error small">{store.downloadErrors.import}</span>{/if}
  </p>
{/if}

<style>
  .model {
    align-items: flex-start;
    padding-top: 10px;
    padding-bottom: 10px;
  }
  .model .label > div {
    margin-bottom: 2px;
  }
  .badge.ok {
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 16%, transparent);
  }
</style>
