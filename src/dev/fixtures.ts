// Reproducible fake data for the dev gallery and screenshot tests.
// Dev-only: never imported by the widget or settings entry points.
import type { ErrorAction, ErrorKind, Layout, WidgetState } from '../lib/ipc';
import { ERROR_KINDS } from '../lib/ipc';

export interface Fixture {
  name: string;
  state: WidgetState;
  layout: Layout;
  levels: number[];
  reducedMotion?: boolean;
}

/** A fixed speech-like level history (24 samples, newest last). */
export const SPEECH_LEVELS = [
  0.04, 0.12, 0.3, 0.1, 0.42, 0.22, 0.58, 0.3, 0.16, 0.52, 0.78, 0.46, 0.96, 0.64, 0.34, 0.6, 0.26, 0.48, 0.2, 0.36,
  0.12, 0.22, 0.08, 0.05,
];

const LAYOUT: Layout = { grow: 'up', width: 384, showPreview: true, reduceTransparency: false };

const ONE_LINE = 'Revisá el middleware de auth';
const LONG =
  'En Bookeame, revisá el middleware de autenticación y agregá un test para el refresh token; después corré la suite de NestJS con PostgreSQL y SQS';
const VERY_LONG = `${LONG} y dejá un comentario en el PR explicando por qué el JWT expira antes del refresh cuando el reloj del contenedor está desfasado`;

/** Mirror of `actions_for` in src-tauri/src/ipc.rs (dev fixtures only). */
export function actionsFor(kind: ErrorKind, hasResult: boolean): ErrorAction[] {
  let v: ErrorAction[];
  switch (kind) {
    case 'accessibilityMissing':
      v = ['copy', 'openAccessibility'];
      break;
    case 'targetChanged':
    case 'targetUnknown':
    case 'deliveryFailed':
    case 'interrupted':
    case 'micLost':
    case 'overflow':
      v = ['copy', 'retry'];
      break;
    case 'deliveryAmbiguous':
    case 'secureField':
      v = ['copy'];
      break;
    case 'modelMissing':
    case 'modelFailed':
    case 'micUnavailable':
    case 'shortcutConflict':
      v = ['openSettings'];
      break;
    case 'micPermission':
      v = ['openMicrophone'];
      break;
    case 'noSpeech':
      v = [];
      break;
  }
  if (!hasResult) v = v.filter((a) => a !== 'copy' && a !== 'retry');
  return [...v, 'dismiss'];
}

const base = (over: Partial<WidgetState>): WidgetState => ({
  sessionId: 7,
  phase: 'recording',
  elapsedMs: 12_000,
  running: true,
  committed: '',
  tentative: '',
  error: null,
  outcome: null,
  sendRefused: false,
  retryTarget: null,
  ...over,
});

const f = (name: string, state: Partial<WidgetState>, extra: Partial<Fixture> = {}): Fixture => ({
  name,
  state: base(state),
  layout: LAYOUT,
  levels: SPEECH_LEVELS,
  ...extra,
});

const NEEDS_NO_RESULT: ErrorKind[] = ['modelMissing', 'modelFailed', 'micPermission', 'micUnavailable', 'noSpeech', 'shortcutConflict'];

export const FIXTURES: Fixture[] = [
  f('listening', { elapsedMs: 1_000 }, { levels: [0.02, 0.05, 0.03] }),
  f('preparing', { phase: 'preparing', elapsedMs: 0, running: false }, { levels: [] }),
  f('recording', { committed: 'Revisá el middleware de', tentative: 'auth' }),
  f('three-lines', {
    committed: 'Revisá el middleware de auth y agregá un test para el refresh token; después corré la suite',
    tentative: 'de NestJS con PostgreSQL',
    elapsedMs: 31_000,
  }),
  f('overflow', { committed: VERY_LONG, elapsedMs: 64_000 }),
  f('paused', { phase: 'paused', running: false, committed: ONE_LINE }),
  f('paused-empty', { phase: 'paused', running: false, elapsedMs: 4_000 }, { levels: [0.1, 0.2, 0.05] }),
  f('finalizing', { phase: 'finalizing', running: false, committed: ONE_LINE }),
  f('delivering', { phase: 'delivering', running: false, committed: ONE_LINE }),
  f('success-inserted', { phase: 'success', running: false, committed: ONE_LINE, outcome: 'inserted' }),
  f('success-pasted', { phase: 'success', running: false, committed: ONE_LINE, outcome: 'pasted' }),
  f('success-copied', { phase: 'success', running: false, committed: ONE_LINE, outcome: 'copied' }),
  f('success-send-refused', {
    phase: 'success',
    running: false,
    committed: ONE_LINE,
    outcome: 'inserted',
    sendRefused: true,
  }),
  ...ERROR_KINDS.map((kind) => {
    const hasResult = !NEEDS_NO_RESULT.includes(kind);
    return f(`error-${kind}`, {
      phase: 'error',
      running: false,
      committed: hasResult ? ONE_LINE : '',
      error: { kind, actions: actionsFor(kind, hasResult) },
      retryTarget: hasResult ? 'Terminal' : null,
    });
  }),
  f('no-preview', { committed: ONE_LINE }, { layout: { ...LAYOUT, showPreview: false } }),
  f('reduced-motion', { committed: ONE_LINE }, { reducedMotion: true }),
  f('reduced-transparency', { committed: ONE_LINE }, { layout: { ...LAYOUT, reduceTransparency: true } }),
  f('grow-down', { committed: LONG }, { layout: { ...LAYOUT, grow: 'down' } }),
];

/** Aliases used by the screenshot suite. */
export const ALIASES: Record<string, string> = { error: 'error-targetChanged' };

export function findFixture(name: string): Fixture | undefined {
  const key = ALIASES[name] ?? name;
  return FIXTURES.find((x) => x.name === key);
}
