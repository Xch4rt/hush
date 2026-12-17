<script lang="ts">
  // Preferences: sidebar sections, every change persisted immediately.
  import { invoke } from '../lib/bridge';
  import type { GlossaryEntry, PositionMode, Settings, UiLanguage } from '../lib/ipc';
  import MicTest from './MicTest.svelte';
  import ModelManager from './ModelManager.svelte';
  import ShortcutField from './ShortcutField.svelte';
  import { store } from './store.svelte';

  const SECTIONS = ['general', 'audio', 'model', 'shortcuts', 'position', 'glossary', 'send', 'privacy'] as const;
  type Section = (typeof SECTIONS)[number];
  const GLOSSARY_MAX = 500;

  let section: Section = $state('general');
  const t = $derived(store.t);
  const s = $derived(store.settings as Settings);

  const set = <K extends keyof Settings>(key: K, value: Settings[K]) => store.update((d) => (d[key] = value));
  const checked = (e: Event) => (e.currentTarget as HTMLInputElement).checked;
  const value = (e: Event) => (e.currentTarget as HTMLInputElement | HTMLSelectElement).value;

  function editGlossary(change: (g: GlossaryEntry[]) => void) {
    void store.update((d) => change(d.glossary));
  }
  const parseAliases = (raw: string) =>
    raw
      .split(',')
      .map((a) => a.trim())
      .filter(Boolean);

  let newTerm = $state('');
  let newBundle = $state('');

  async function resetPosition() {
    try {
      store.settings = await invoke<Settings>('reset_position');
    } catch {
      /* not in Tauri */
    }
  }
</script>

<div class="prefs">
  <nav aria-label={t('s.title')}>
    {#each SECTIONS as id (id)}
      <button type="button" class="nav" aria-current={section === id ? 'page' : undefined} onclick={() => (section = id)}>
        {t(`s.nav.${id}`)}
      </button>
    {/each}
  </nav>

  <main>
    <h1>{t(`s.nav.${section}`)}</h1>
    {#if store.saveError && store.saveError.field === 'general'}
      <p class="error" role="alert">{t('s.error', { message: store.saveError.message })}</p>
    {/if}

    {#if section === 'general'}
      <div class="group">
        <div class="row">
          <label for="ui-lang">{t('g.uiLanguage')}</label>
          <select id="ui-lang" value={s.uiLanguage} onchange={(e) => set('uiLanguage', value(e) as UiLanguage)}>
            <option value="auto">{t('g.lang.auto')}</option>
            <option value="es">{t('g.lang.es')}</option>
            <option value="en">{t('g.lang.en')}</option>
          </select>
        </div>
        <div class="row">
          <label for="dict-lang">{t('g.dictationLanguage')}</label>
          <select
            id="dict-lang"
            value={s.dictationLanguage}
            onchange={(e) => set('dictationLanguage', value(e) as UiLanguage)}
          >
            <option value="auto">{t('g.lang.auto')}</option>
            <option value="es">{t('g.lang.es')}</option>
            <option value="en">{t('g.lang.en')}</option>
          </select>
        </div>
      </div>
      <div class="group">
        <div class="row">
          <label for="login">{t('g.launchAtLogin')}</label>
          <input id="login" type="checkbox" role="switch" checked={s.launchAtLogin} onchange={(e) => set('launchAtLogin', checked(e))} />
        </div>
        <div class="row">
          <label for="warm">{t('g.keepWarm')}<br /><span class="muted small">{t('g.keepWarmHint')}</span></label>
          <input id="warm" type="checkbox" role="switch" checked={s.keepWarm} onchange={(e) => set('keepWarm', checked(e))} />
        </div>
        <div class="row">
          <label for="preview">{t('g.showPreview')}</label>
          <input id="preview" type="checkbox" role="switch" checked={s.showPreview} onchange={(e) => set('showPreview', checked(e))} />
        </div>
      </div>
      {#if store.status}<p class="muted small">{t('g.version', { version: store.status.version })}</p>{/if}
    {:else if section === 'audio'}
      <MicTest />
    {:else if section === 'model'}
      <div class="group">
        <div class="row">
          <label for="gpu">{t('m.gpu')}</label>
          <input id="gpu" type="checkbox" role="switch" checked={s.useGpu} onchange={(e) => set('useGpu', checked(e))} />
        </div>
        {#if store.status}
          <div class="row small" role="status">
            <span class="label">{t('m.state', { state: t(`m.state.${store.status.modelState}`) })}</span>
            {#if store.status.backend}<span class="muted">{t('m.backend', { backend: store.status.backend })}</span>{/if}
          </div>
        {/if}
      </div>
      <ModelManager advanced />
    {:else if section === 'shortcuts'}
      {#if store.status?.startConflict}<p class="error" role="alert">{t('k.startConflict')}</p>{/if}
      <div class="group">
        <ShortcutField field="start" label={t('k.start')} />
        <ShortcutField field="finish" label={t('k.finish')} />
        <ShortcutField field="finishSend" label={t('k.finishSend')} />
        <ShortcutField field="pause" label={t('k.pause')} />
        <ShortcutField field="cancel" label={t('k.cancel')} />
      </div>
      <p class="muted small">{t('k.hint')}</p>
    {:else if section === 'position'}
      <div class="group">
        <div class="row">
          <label for="pos">{t('pos.mode')}</label>
          <select id="pos" value={s.position} onchange={(e) => set('position', value(e) as PositionMode)}>
            <option value="bottom">{t('pos.bottom')}</option>
            <option value="top">{t('pos.top')}</option>
            <option value="custom">{t('pos.custom')}</option>
          </select>
        </div>
        <div class="row">
          <span class="label muted small">{t('pos.hint')}</span>
          <button type="button" onclick={resetPosition}>{t('pos.reset')}</button>
        </div>
      </div>
    {:else if section === 'glossary'}
      <p class="muted">{t('gl.hint')}</p>
      <table class="group glossary">
        <thead>
          <tr><th scope="col">{t('gl.term')}</th><th scope="col">{t('gl.aliases')}</th><th></th></tr>
        </thead>
        <tbody>
          {#each s.glossary as entry, i (i)}
            <tr>
              <td>
                <input
                  type="text"
                  aria-label={t('gl.term')}
                  value={entry.term}
                  onchange={(e) => {
                    const v = value(e).trim();
                    editGlossary((g) => (v ? (g[i] = { ...entry, term: v }) : g.splice(i, 1)));
                  }}
                />
              </td>
              <td>
                <input
                  type="text"
                  aria-label={t('gl.aliases')}
                  value={entry.aliases.join(', ')}
                  onchange={(e) => editGlossary((g) => (g[i] = { ...entry, aliases: parseAliases(value(e)) }))}
                />
              </td>
              <td>
                <button type="button" class="link" aria-label={t('gl.remove', { term: entry.term })} onclick={() => editGlossary((g) => g.splice(i, 1))}>
                  −
                </button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
      <form
        class="add"
        onsubmit={(e) => {
          e.preventDefault();
          const term = newTerm.trim();
          if (!term || s.glossary.length >= GLOSSARY_MAX) return;
          editGlossary((g) => g.push({ term, aliases: [] }));
          newTerm = '';
        }}
      >
        <input type="text" aria-label={t('gl.term')} bind:value={newTerm} />
        <button type="submit" disabled={s.glossary.length >= GLOSSARY_MAX}>{t('gl.add')}</button>
        <span class="muted small">{t('gl.count', { n: s.glossary.length, max: GLOSSARY_MAX })}</span>
      </form>
    {:else if section === 'send'}
      <p>{t('send.hint')}</p>
      <p class="warning" role="note">{t('send.warning')}</p>
      <div class="group">
        {#each s.sendAllowed as id (id)}
          <div class="row">
            <code class="label">{id}</code>
            <button type="button" aria-label={t('send.remove', { id })} onclick={() => store.update((d) => (d.sendAllowed = d.sendAllowed.filter((x) => x !== id)))}>
              −
            </button>
          </div>
        {:else}
          <div class="row muted">{t('send.empty')}</div>
        {/each}
      </div>
      <form
        class="add"
        onsubmit={(e) => {
          e.preventDefault();
          const id = newBundle.trim();
          if (!/^[A-Za-z0-9.-]+$/.test(id) || s.sendAllowed.includes(id)) return;
          void store.update((d) => d.sendAllowed.push(id));
          newBundle = '';
        }}
      >
        <input type="text" spellcheck="false" placeholder={t('send.placeholder')} aria-label={t('send.placeholder')} bind:value={newBundle} />
        <button type="submit">{t('send.add')}</button>
      </form>
    {:else if section === 'privacy'}
      <ul class="privacy">
        <li>{t('priv.p1')}</li>
        <li>{t('priv.p2')}</li>
        <li>{t('priv.p3')}</li>
        <li>{t('priv.p4')}</li>
      </ul>
      {#if store.models}
        <h2>{t('priv.folder')}</h2>
        <p><code class="path">{store.models.directory}</code></p>
      {/if}
    {/if}
  </main>
</div>

<style>
  .prefs {
    display: flex;
    min-height: 100vh;
  }
  nav {
    flex: none;
    width: 176px;
    padding: 16px 10px;
    background: var(--sidebar);
    border-right: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .nav {
    text-align: left;
    border: 0;
    box-shadow: none;
    background: none;
    padding: 5px 10px;
  }
  .nav[aria-current='page'] {
    background: color-mix(in srgb, var(--accent) 20%, transparent);
    font-weight: 600;
  }
  main {
    flex: 1;
    min-width: 0;
    padding: 20px 28px;
    overflow: auto;
  }
  .glossary {
    width: 100%;
    border-collapse: collapse;
  }
  .glossary th {
    text-align: left;
    font-weight: 500;
    color: var(--muted);
    padding: 6px 10px;
  }
  .glossary td {
    padding: 4px 10px;
    border-top: 1px solid var(--line);
  }
  .glossary input {
    width: 100%;
    box-sizing: border-box;
  }
  .add {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .warning {
    padding: 8px 12px;
    border-radius: 8px;
    background: color-mix(in srgb, #f59e0b 16%, transparent);
  }
  .privacy {
    line-height: 1.8;
    padding-left: 18px;
  }
  .path {
    user-select: text;
    word-break: break-all;
  }
</style>
