// Thin, lazily loaded wrapper over the Tauri API. Views never import
// `@tauri-apps/api` directly, so the dev gallery and unit tests run in a
// plain browser (or jsdom) where every call is a harmless no-op.

import type { WidgetAction } from './ipc';

export const inTauri = (): boolean => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export type Unlisten = () => void;

export async function invoke<T = void>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri()) return Promise.reject(new Error(`bridge: "${cmd}" needs Tauri`));
  const core = await import('@tauri-apps/api/core');
  return core.invoke<T>(cmd, args);
}

/** Subscribe to a backend event; `handler` receives the raw payload. */
export async function listen(event: string, handler: (payload: unknown) => void): Promise<Unlisten> {
  if (!inTauri()) return () => {};
  const ev = await import('@tauri-apps/api/event');
  return ev.listen<unknown>(event, (e) => handler(e.payload));
}

/** Fire-and-forget widget action; failures are logged, never thrown at the UI. */
export function widgetAction(action: WidgetAction): void {
  invoke('widget_action', { action }).catch((e: unknown) => console.warn('widget_action', e));
}

export function widgetSettled(sessionId: number): void {
  invoke('widget_settled', { sessionId }).catch((e: unknown) => console.warn('widget_settled', e));
}

/**
 * Start a native window drag. On macOS the native drag loop swallows the
 * mouseup, so the end of the drag is detected from `mouseup` (if it arrives)
 * or from window-move events going quiet; `widget_drag_end` fires once.
 */
export async function startWindowDrag(): Promise<void> {
  if (!inTauri()) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  const win = getCurrentWindow();
  let moved = false;
  let done = false;
  let quiet: ReturnType<typeof setTimeout> | undefined;
  let unlistenMove: Unlisten = () => {};
  const finish = () => {
    if (done) return;
    done = true;
    clearTimeout(quiet);
    unlistenMove();
    window.removeEventListener('mouseup', onUp, true);
    if (moved) invoke('widget_drag_end').catch(() => {});
  };
  const onUp = () => finish();
  window.addEventListener('mouseup', onUp, true);
  unlistenMove = await win.onMoved(() => {
    moved = true;
    clearTimeout(quiet);
    quiet = setTimeout(finish, 350);
  });
  // A click without movement never produces move events.
  quiet = setTimeout(() => {
    if (!moved) finish();
  }, 1500);
  await win.startDragging();
}
