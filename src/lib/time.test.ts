import { describe, expect, it } from 'vitest';
import { SessionClock, formatElapsed } from './time';

describe('formatElapsed', () => {
  it('formats m:ss and h:mm:ss', () => {
    expect(formatElapsed(0)).toBe('0:00');
    expect(formatElapsed(12_400)).toBe('0:12');
    expect(formatElapsed(65_000)).toBe('1:05');
    expect(formatElapsed(3_600_000 + 61_000)).toBe('1:01:01');
    expect(formatElapsed(-5)).toBe('0:00');
  });

  it('extrapolates only while running', () => {
    let t = 1000;
    const c = new SessionClock(() => t);
    c.sync(5000, true);
    t += 2500;
    expect(c.read()).toBe(7500);
    c.sync(7500, false);
    t += 10_000;
    expect(c.read()).toBe(7500);
  });
});
