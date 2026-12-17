import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';

const handlers: ((p: unknown) => void)[] = [];
vi.mock('../lib/bridge', () => ({
  listen: vi.fn(async (_ev: string, h: (p: unknown) => void) => {
    handlers.push(h);
    return () => {};
  }),
  widgetAction: vi.fn(),
  widgetSettled: vi.fn(),
  startWindowDrag: vi.fn(),
  inTauri: () => false,
}));

const { default: App } = await import('./App.svelte');

const emit = async (p: unknown) => {
  handlers.forEach((h) => h(p));
  await tick();
};
const stateEv = (sessionId: number, over: Record<string, unknown> = {}) => ({
  type: 'state',
  sessionId,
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

describe('widget App', () => {
  it('ignores level and transcript events from stale sessions', async () => {
    const { container } = render(App);
    await tick();
    await emit(stateEv(2));
    const samples = () => container.querySelector('canvas')?.getAttribute('data-samples');
    expect(samples()).toBe('0');

    await emit({ type: 'level', sessionId: 1, level: 0.9 });
    expect(samples()).toBe('0');
    await emit({ type: 'level', sessionId: 2, level: 0.4 });
    expect(samples()).toBe('1');

    await emit({ type: 'transcript', sessionId: 1, committed: 'viejo', tentative: '' });
    expect(container.textContent).not.toContain('viejo');
    await emit({ type: 'transcript', sessionId: 2, committed: 'nuevo', tentative: 'texto' });
    expect(container.textContent).toContain('nuevo texto');
  });

  it('drops malformed payloads and hides when idle', async () => {
    const { container } = render(App);
    await tick();
    await emit({ type: 'state', phase: 'recording' });
    expect(container.querySelector('section')).toBeNull();
    await emit(stateEv(5));
    expect(screen.getByText(/Listening|Escuchando/, { ignore: '[role=status]' })).toBeTruthy();
    await emit(stateEv(5, { phase: 'idle', running: false }));
    expect(container.querySelector('section')).toBeNull();
  });
});
