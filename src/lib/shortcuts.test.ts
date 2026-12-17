import { describe, expect, it } from 'vitest';
import { accelerator, prettyShortcut } from './shortcuts';

const key = (code: string, mods: Partial<Record<'altKey' | 'shiftKey' | 'ctrlKey' | 'metaKey', boolean>> = {}) => ({
  code,
  altKey: false,
  shiftKey: false,
  ctrlKey: false,
  metaKey: false,
  ...mods,
});

describe('shortcuts', () => {
  it('builds accelerators in the backend syntax', () => {
    expect(accelerator(key('Space', { altKey: true }))).toBe('Alt+Space');
    expect(accelerator(key('Enter', { altKey: true, shiftKey: true }))).toBe('Alt+Shift+Enter');
    expect(accelerator(key('KeyP', { altKey: true }))).toBe('Alt+KeyP');
    expect(accelerator(key('Escape'))).toBe('Escape');
    expect(accelerator(key('KeyD', { metaKey: true, ctrlKey: true }))).toBe('Control+Super+KeyD');
  });

  it('waits while only modifiers are pressed', () => {
    expect(accelerator(key('AltLeft', { altKey: true }))).toBeNull();
    expect(accelerator(key('MetaRight', { metaKey: true }))).toBeNull();
  });

  it('pretty-prints', () => {
    expect(prettyShortcut('Alt+Space')).toBe('⌥ Espacio');
    expect(prettyShortcut('Alt+Shift+Enter', 'en')).toBe('⌥ ⇧ Return');
    expect(prettyShortcut('Alt+KeyP')).toBe('⌥ P');
  });
});
