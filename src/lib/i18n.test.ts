import { describe, expect, it } from 'vitest';
import { dictionaries, resolveLocale, translator } from './i18n';

const placeholders = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

describe('i18n', () => {
  it('has the same keys in every locale', () => {
    expect(Object.keys(dictionaries.en).sort()).toEqual(Object.keys(dictionaries.es).sort());
  });

  it('keeps placeholders consistent and strings non-empty', () => {
    for (const [key, es] of Object.entries(dictionaries.es)) {
      const en = dictionaries.en[key as keyof typeof dictionaries.en];
      expect(es.length, key).toBeGreaterThan(0);
      expect(en.length, key).toBeGreaterThan(0);
      expect(placeholders(en), key).toEqual(placeholders(es));
    }
  });

  it('resolves the locale', () => {
    expect(resolveLocale('en', 'es-NI')).toBe('en');
    expect(resolveLocale('auto', 'es-NI')).toBe('es');
    expect(resolveLocale(null, 'en-US')).toBe('en');
  });

  it('interpolates', () => {
    expect(translator('es')('w.action.retryIn', { target: 'Terminal' })).toBe('Insertar en Terminal');
  });
});
