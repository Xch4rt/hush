import { describe, expect, it } from 'vitest';
import fixtures from './__fixtures__/ipc.json';
import { isSettingsEvent, isWidgetAction, isWidgetEvent, isWidgetState, stateFromEvent } from './ipc';

// `ipc.json` is written by `cargo test ipc::tests::contract_fixtures`; if the
// Rust contract changes shape, this suite fails until `ipc.ts` follows.
describe('IPC contract (Rust fixtures)', () => {
  it.each(['state', 'level', 'transcript', 'layout'] as const)('accepts the %s widget event', (name) => {
    expect(isWidgetEvent(fixtures[name])).toBe(true);
  });

  it('parses the state payload into a WidgetState', () => {
    const ev = fixtures.state as unknown;
    if (!isWidgetEvent(ev) || ev.type !== 'state') throw new Error('not a state event');
    const s = stateFromEvent(ev);
    expect(isWidgetState(s)).toBe(true);
    expect(s.error?.actions).toEqual(['copy', 'retry', 'dismiss']);
  });

  it('accepts every widget action', () => {
    for (const a of fixtures.actions) expect(isWidgetAction(a)).toBe(true);
  });

  it('accepts the settings event', () => {
    expect(isSettingsEvent(fixtures.settingsEvent)).toBe(true);
  });

  it('rejects malformed payloads', () => {
    expect(isWidgetEvent({ ...fixtures.level, sessionId: '3' })).toBe(false);
    expect(isWidgetEvent({ ...fixtures.state, phase: 'dancing' })).toBe(false);
    expect(isWidgetEvent({ type: 'layout', grow: 'up' })).toBe(false);
    expect(isWidgetAction('rm -rf')).toBe(false);
    expect(isSettingsEvent({ type: 'micLevel', level: 'loud' })).toBe(false);
  });
});
