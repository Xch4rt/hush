// Settings-window state: one reactive store shared by onboarding and
// preferences. Every write goes through `update_settings` with the full
// object, and the value the backend returns replaces the local copy.
import { invoke, listen } from '../lib/bridge';
import type { Unlisten } from '../lib/bridge';
import { SETTINGS_EVENT, isSettingsEvent, isShortcutError } from '../lib/ipc';
import type { InputDevice, ModelsView, Settings, ShortcutError, Status } from '../lib/ipc';
import { resolveLocale, translator } from '../lib/i18n';
import type { Locale } from '../lib/i18n';

export interface Progress {
  received: number;
  total: number;
}

class Store {
  settings: Settings | null = $state(null);
  status: Status | null = $state(null);
  models: ModelsView | null = $state(null);
  inputs: InputDevice[] = $state([]);
  progress: Record<string, Progress> = $state({});
  downloadErrors: Record<string, string> = $state({});
  micLevel = $state(0);
  saveError: ShortcutError | null = $state(null);
  loadError: string | null = $state(null);

  locale: Locale = $derived(resolveLocale(this.settings?.uiLanguage));
  t = $derived(translator(this.locale));

  private rehearsal = new Set<(text: string) => void>();
  private unlisten: Unlisten | null = null;

  async init(): Promise<void> {
    this.unlisten = await listen(SETTINGS_EVENT, (p) => this.onEvent(p));
    try {
      const [settings, status, models, inputs] = await Promise.all([
        invoke<Settings>('get_settings'),
        invoke<Status>('status'),
        invoke<ModelsView>('models'),
        invoke<InputDevice[]>('list_inputs'),
      ]);
      this.settings = settings;
      this.status = status;
      this.models = models;
      this.inputs = inputs;
    } catch (e) {
      this.loadError = String(e);
    }
  }

  dispose(): void {
    this.unlisten?.();
  }

  private onEvent(p: unknown): void {
    if (!isSettingsEvent(p)) return;
    switch (p.type) {
      case 'modelState':
        if (this.status) this.status = { ...this.status, modelState: p.state, backend: p.backend };
        break;
      case 'downloadProgress':
        this.progress = { ...this.progress, [p.id]: { received: p.received, total: p.total } };
        break;
      case 'downloadDone': {
        const { [p.id]: _done, ...rest } = this.progress;
        this.progress = rest;
        if (!p.ok && p.error && p.error !== 'cancelled') this.downloadErrors = { ...this.downloadErrors, [p.id]: p.error };
        void this.refreshModels();
        void this.reloadSettings();
        break;
      }
      case 'micLevel':
        this.micLevel = p.level;
        break;
      case 'rehearsal':
        this.rehearsal.forEach((f) => f(p.text));
        break;
      case 'permissions':
        if (this.status) {
          const mic = (['granted', 'denied', 'notDetermined', 'restricted'] as const).find((m) => m === p.microphone);
          this.status = { ...this.status, microphone: mic ?? this.status.microphone, accessibility: p.accessibility };
        }
        break;
    }
  }

  onRehearsal(f: (text: string) => void): () => void {
    this.rehearsal.add(f);
    return () => this.rehearsal.delete(f);
  }

  async reloadSettings(): Promise<void> {
    this.settings = await invoke<Settings>('get_settings');
  }

  async refreshStatus(): Promise<void> {
    this.status = await invoke<Status>('status');
  }

  async refreshModels(): Promise<void> {
    this.models = await invoke<ModelsView>('models');
  }

  async refreshInputs(): Promise<void> {
    this.inputs = await invoke<InputDevice[]>('list_inputs');
  }

  /** Apply `change` to a copy of the settings and persist it. */
  async update(change: (draft: Settings) => void): Promise<boolean> {
    if (!this.settings) return false;
    const next = $state.snapshot(this.settings) as Settings;
    change(next);
    try {
      this.settings = await invoke<Settings>('update_settings', { next });
      this.saveError = null;
      return true;
    } catch (e) {
      this.saveError = isShortcutError(e) ? e : { field: 'general', message: String(e) };
      return false;
    }
  }

  async download(id: string): Promise<void> {
    const { [id]: _old, ...rest } = this.downloadErrors;
    this.downloadErrors = rest;
    this.progress = { ...this.progress, [id]: { received: 0, total: 0 } };
    try {
      await invoke('download_model', { id });
    } catch (e) {
      const msg = String(e);
      if (msg !== 'cancelled') this.downloadErrors = { ...this.downloadErrors, [id]: msg };
    } finally {
      const { [id]: _p, ...others } = this.progress;
      this.progress = others;
      await this.refreshModels();
      await this.reloadSettings();
    }
  }

  async cancelDownload(id: string): Promise<void> {
    await invoke('cancel_download', { id });
  }

  async importModel(): Promise<void> {
    try {
      await invoke('import_model');
    } catch (e) {
      this.downloadErrors = { ...this.downloadErrors, import: String(e) };
    }
    await this.refreshModels();
  }

  async deleteModel(file: string): Promise<void> {
    await invoke('delete_model', { file });
    await this.refreshModels();
    await this.reloadSettings();
  }
}

export const store = new Store();
