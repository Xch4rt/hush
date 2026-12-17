import { afterEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import Dictado from './Dictado.svelte';
import type { Layout, WidgetState } from '../lib/ipc';
import { translator } from '../lib/i18n';

const t = translator('es');
const layout: Layout = { grow: 'up', width: 384, showPreview: true, reduceTransparency: false };
const state = (over: Partial<WidgetState> = {}): WidgetState => ({
  sessionId: 1,
  phase: 'recording',
  elapsedMs: 0,
  running: true,
  committed: '',
  tentative: '',
  error: null,
  outcome: null,
  sendRefused: false,
  retryTarget: null,
  ...over,
});
const props = (s: WidgetState, extra: Record<string, unknown> = {}) => ({
  state: s,
  layout,
  levels: [],
  elapsedMs: s.elapsedMs,
  t,
  ...extra,
});

afterEach(() => vi.useRealTimers());

describe('Dictado', () => {
  it('shows "Escuchando…" before any text', () => {
    render(Dictado, props(state()));
    expect(screen.getByText('Escuchando…', { ignore: '[role=status]' })).toBeTruthy();
    expect(screen.getByRole('status').textContent).toBe('Escuchando');
  });

  it('distinguishes preparing from listening', () => {
    render(Dictado, props(state({ phase: 'preparing', running: false })));
    expect(screen.getByText('Preparando…', { ignore: '[role=status]' })).toBeTruthy();
  });

  it('formats the timer', () => {
    render(Dictado, props(state({ elapsedMs: 72_400 })));
    expect(screen.getByText('1:12', { ignore: '[role=status]' })).toBeTruthy();
  });

  it('swaps pause for resume and reports actions', async () => {
    const onAction = vi.fn();
    const { rerender } = render(Dictado, props(state({ committed: 'Hola' }), { onAction }));
    await fireEvent.click(screen.getByRole('button', { name: 'Pausar' }));
    expect(onAction).toHaveBeenCalledWith('togglePause');
    await rerender(props(state({ phase: 'paused', running: false }), { onAction }));
    expect(screen.queryByRole('button', { name: 'Pausar' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Reanudar' })).toBeTruthy();
    expect(screen.getByText('En pausa', { ignore: '[role=status]' })).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Terminar' }));
    expect(onAction).toHaveBeenLastCalledWith('finish');
  });

  it('renders error actions with the held result', async () => {
    const onAction = vi.fn();
    render(
      Dictado,
      props(
        state({
          phase: 'error',
          running: false,
          committed: 'Revisá el middleware',
          tentative: 'de auth',
          retryTarget: 'Terminal',
          error: { kind: 'targetChanged', actions: ['copy', 'retry', 'dismiss'] },
        }),
        { onAction },
      ),
    );
    expect(screen.getByText('Cambió la ventana de destino', { ignore: '[role=status]' })).toBeTruthy();
    expect(screen.getByText('Revisá el middleware de auth', { ignore: '[role=status]' })).toBeTruthy();
    const labels = screen.getAllByRole('button').map((b) => b.textContent?.trim());
    expect(labels).toEqual(['Copiar', 'Insertar en Terminal', 'Descartar']);
    await fireEvent.click(screen.getByRole('button', { name: 'Insertar en Terminal' }));
    expect(onAction).toHaveBeenCalledWith('retry');
  });

  it('auto-dismisses "no speech"', () => {
    vi.useFakeTimers();
    const onAction = vi.fn();
    render(
      Dictado,
      props(state({ phase: 'error', running: false, error: { kind: 'noSpeech', actions: ['dismiss'] } }), { onAction }),
    );
    expect(screen.getByText('No se detectó voz', { ignore: '[role=status]' })).toBeTruthy();
    vi.advanceTimersByTime(1700);
    expect(onAction).not.toHaveBeenCalled();
    vi.advanceTimersByTime(200);
    expect(onAction).toHaveBeenCalledWith('dismiss');
  });

  it('confirms success, then fades and settles', () => {
    vi.useFakeTimers();
    const onSettled = vi.fn();
    render(
      Dictado,
      props(state({ sessionId: 9, phase: 'success', running: false, outcome: 'pasted', sendRefused: true }), { onSettled }),
    );
    expect(screen.getByText(/Pegado/, { ignore: '[role=status]' })).toBeTruthy();
    expect(screen.getByText('· sin enviar', { ignore: '[role=status]' })).toBeTruthy();
    vi.advanceTimersByTime(1100);
    expect(onSettled).toHaveBeenCalledWith(9);
  });

  it('keeps the whole transcript in the DOM beyond three lines', () => {
    const long = Array.from({ length: 60 }, (_, i) => `palabra${i}`).join(' ');
    const { container } = render(Dictado, props(state({ committed: long, tentative: 'final' })));
    const text = container.querySelector('.viewport .text');
    expect(text?.textContent).toContain(long);
    expect(text?.textContent).toContain('final');
    expect(container.querySelector('.viewport')?.getAttribute('aria-live')).toBe('off');
    expect(Number(container.querySelector('.body')?.getAttribute('data-lines'))).toBeLessThanOrEqual(3);
  });

  it('hides the transcript when preview is off but keeps error actions', () => {
    const off = { ...layout, showPreview: false };
    const { container, rerender } = render(Dictado, { ...props(state({ committed: 'secreto' })), layout: off });
    expect(container.textContent).not.toContain('secreto');
    void rerender({
      ...props(state({ phase: 'error', running: false, error: { kind: 'modelMissing', actions: ['openSettings', 'dismiss'] } })),
      layout: off,
    });
    expect(screen.getByRole('button', { name: 'Ajustes' })).toBeTruthy();
  });
});
