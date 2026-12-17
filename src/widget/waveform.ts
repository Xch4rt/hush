// Pure helpers for the waveform, kept outside the component so they are
// unit-testable and shared with the dev gallery.

export const BAR_COUNT = 24;
export const WAVE_W = 106;
export const WAVE_H = 28;
export const BAR_W = 2.6;
export const MIN_BAR = 3; // silence renders as 3pt dots
export const ATTACK_MS = 35;
export const DECAY_MS = 160;

/** Gentle centre-weighted envelope: edge bars stay smaller than the middle. */
export function envelope(i: number, n = BAR_COUNT): number {
  return 0.45 + 0.55 * Math.sin((Math.PI * (i + 0.5)) / n);
}

/** Push a new level into a fixed-size history (newest on the right). */
export function pushLevel(history: readonly number[], level: number, n = BAR_COUNT): number[] {
  const next = [...history, Math.min(1, Math.max(0, level))];
  return next.length > n ? next.slice(next.length - n) : next;
}

/** Target bar heights (pt) for a history; missing samples are silence. */
export function targetHeights(history: readonly number[], n = BAR_COUNT): number[] {
  const pad = n - history.length;
  return Array.from({ length: n }, (_, i) => {
    const level = i < pad ? 0 : (history[i - pad] ?? 0);
    // Perceptual curve so quiet speech is still visible.
    const v = Math.sqrt(Math.min(1, Math.max(0, level)));
    return MIN_BAR + (WAVE_H - MIN_BAR) * v * envelope(i, n);
  });
}

/** One-pole smoothing with separate attack/decay time constants. */
export function approach(current: number, target: number, dtMs: number): number {
  const tau = target > current ? ATTACK_MS : DECAY_MS;
  return current + (target - current) * (1 - Math.exp(-dtMs / tau));
}
