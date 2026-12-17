// Typed mirror of `src-tauri/src/ipc.rs`. Every payload that crosses the
// bridge is validated with the guards below before it reaches a component;
// anything malformed is dropped (and logged in dev) instead of crashing a view.

export const WIDGET_EVENT = 'hush://widget';
export const SETTINGS_EVENT = 'hush://settings';

export const PHASES = [
  'idle',
  'preparing',
  'recording',
  'paused',
  'finalizing',
  'delivering',
  'success',
  'error',
  'cancelled',
] as const;
export type Phase = (typeof PHASES)[number];

export const OUTCOMES = ['inserted', 'pasted', 'sent', 'copied'] as const;
export type DeliveryOutcome = (typeof OUTCOMES)[number];

export const ERROR_KINDS = [
  'modelMissing',
  'modelFailed',
  'micPermission',
  'micUnavailable',
  'micLost',
  'overflow',
  'accessibilityMissing',
  'targetChanged',
  'targetUnknown',
  'secureField',
  'deliveryFailed',
  'deliveryAmbiguous',
  'interrupted',
  'noSpeech',
  'shortcutConflict',
] as const;
export type ErrorKind = (typeof ERROR_KINDS)[number];

export const ERROR_ACTIONS = ['copy', 'retry', 'dismiss', 'openSettings', 'openAccessibility', 'openMicrophone'] as const;
export type ErrorAction = (typeof ERROR_ACTIONS)[number];

export const WIDGET_ACTIONS = ['togglePause', 'finish', 'cancel', ...ERROR_ACTIONS] as const;
export type WidgetAction = (typeof WIDGET_ACTIONS)[number];

export type Grow = 'up' | 'down';

export interface ErrorInfo {
  kind: ErrorKind;
  actions: ErrorAction[];
}

export interface WidgetState {
  sessionId: number;
  phase: Phase;
  elapsedMs: number;
  running: boolean;
  committed: string;
  tentative: string;
  error: ErrorInfo | null;
  outcome: DeliveryOutcome | null;
  sendRefused: boolean;
  retryTarget: string | null;
}

export interface Layout {
  grow: Grow;
  width: number;
  showPreview: boolean;
  reduceTransparency: boolean;
}

export type WidgetEvent =
  | ({ type: 'state' } & WidgetState)
  | { type: 'level'; sessionId: number; level: number }
  | { type: 'transcript'; sessionId: number; committed: string; tentative: string }
  | ({ type: 'layout' } & Layout);

export type ModelState = 'unloaded' | 'loading' | 'ready' | 'failed';
export type MicPermission = 'granted' | 'denied' | 'notDetermined' | 'restricted';

export type SettingsEvent =
  | { type: 'modelState'; state: ModelState; backend: string | null }
  | { type: 'downloadProgress'; id: string; received: number; total: number }
  | { type: 'downloadDone'; id: string; ok: boolean; error: string | null }
  | { type: 'micLevel'; level: number }
  | { type: 'rehearsal'; text: string }
  | { type: 'permissions'; microphone: string; accessibility: boolean };

// ---- command payloads (settings window) -----------------------------------

export interface GlossaryEntry {
  term: string;
  aliases: string[];
}

export type Anchor = { kind: 'bottom' } | { kind: 'top' } | { kind: 'custom'; fx: number; fy: number };

export interface Shortcuts {
  start: string;
  finish: string;
  finishSend: string;
  pause: string;
  cancel: string;
}

export type UiLanguage = 'auto' | 'es' | 'en';
export type PositionMode = 'bottom' | 'top' | 'custom';

export interface Settings {
  version: number;
  uiLanguage: UiLanguage;
  dictationLanguage: UiLanguage;
  inputDevice: string | null;
  model: string | null;
  useGpu: boolean;
  keepWarm: boolean;
  shortcuts: Shortcuts;
  position: PositionMode;
  customPositions: Record<string, Anchor>;
  showPreview: boolean;
  glossary: GlossaryEntry[];
  launchAtLogin: boolean;
  sendAllowed: string[];
  onboardingDone: boolean;
}

export interface ShortcutError {
  field: string;
  message: string;
}

export interface Status {
  microphone: MicPermission;
  accessibility: boolean;
  modelState: ModelState;
  backend: string | null;
  startConflict: boolean;
  launchAtLogin: boolean;
  version: string;
}

export interface InputDevice {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface ModelSpec {
  id: string;
  file: string;
  label: string;
  size: number;
  sha256: string;
  license: string;
  recommended: boolean;
  noteEs: string;
  noteEn: string;
}

export interface InstalledModel {
  file: string;
  size: number;
  catalogueId: string | null;
  intact: boolean;
}

export interface ModelsView {
  catalogue: ModelSpec[];
  installed: InstalledModel[];
  active: string | null;
  downloading: string[];
  source: string;
  revision: string;
  directory: string;
}

// ---- guards ----------------------------------------------------------------

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === 'object' && v !== null && !Array.isArray(v);
const isStr = (v: unknown): v is string => typeof v === 'string';
const isNum = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const isBool = (v: unknown): v is boolean => typeof v === 'boolean';
const isNullable = <T>(v: unknown, g: (x: unknown) => x is T): v is T | null => v === null || g(v);
const oneOf =
  <T extends string>(list: readonly T[]) =>
  (v: unknown): v is T =>
    isStr(v) && (list as readonly string[]).includes(v);

export const isPhase = oneOf(PHASES);
export const isOutcome = oneOf(OUTCOMES);
export const isErrorKind = oneOf(ERROR_KINDS);
export const isErrorAction = oneOf(ERROR_ACTIONS);
export const isWidgetAction = oneOf(WIDGET_ACTIONS);
const isGrow = oneOf(['up', 'down'] as const);
const isModelState = oneOf(['unloaded', 'loading', 'ready', 'failed'] as const);

export function isErrorInfo(v: unknown): v is ErrorInfo {
  return isObj(v) && isErrorKind(v.kind) && Array.isArray(v.actions) && v.actions.every(isErrorAction);
}

export function isWidgetState(v: unknown): v is WidgetState {
  return (
    isObj(v) &&
    isNum(v.sessionId) &&
    isPhase(v.phase) &&
    isNum(v.elapsedMs) &&
    isBool(v.running) &&
    isStr(v.committed) &&
    isStr(v.tentative) &&
    isNullable(v.error, isErrorInfo) &&
    isNullable(v.outcome, isOutcome) &&
    isBool(v.sendRefused) &&
    isNullable(v.retryTarget, isStr)
  );
}

export function isWidgetEvent(v: unknown): v is WidgetEvent {
  if (!isObj(v)) return false;
  switch (v.type) {
    case 'state':
      return isWidgetState(v);
    case 'level':
      return isNum(v.sessionId) && isNum(v.level);
    case 'transcript':
      return isNum(v.sessionId) && isStr(v.committed) && isStr(v.tentative);
    case 'layout':
      return isGrow(v.grow) && isNum(v.width) && isBool(v.showPreview) && isBool(v.reduceTransparency);
    default:
      return false;
  }
}

export function isSettingsEvent(v: unknown): v is SettingsEvent {
  if (!isObj(v)) return false;
  switch (v.type) {
    case 'modelState':
      return isModelState(v.state) && isNullable(v.backend, isStr);
    case 'downloadProgress':
      return isStr(v.id) && isNum(v.received) && isNum(v.total);
    case 'downloadDone':
      return isStr(v.id) && isBool(v.ok) && isNullable(v.error, isStr);
    case 'micLevel':
      return isNum(v.level);
    case 'rehearsal':
      return isStr(v.text);
    case 'permissions':
      return isStr(v.microphone) && isBool(v.accessibility);
    default:
      return false;
  }
}

export function isShortcutError(v: unknown): v is ShortcutError {
  return isObj(v) && isStr(v.field) && isStr(v.message);
}

/** Strip the `type` tag so the result is a plain `WidgetState`. */
export function stateFromEvent(ev: Extract<WidgetEvent, { type: 'state' }>): WidgetState {
  const { type: _type, ...rest } = ev;
  return rest;
}
