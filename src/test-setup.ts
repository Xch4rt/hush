import '@testing-library/svelte/vitest';

// jsdom has no canvas backend; the waveform simply skips drawing.
HTMLCanvasElement.prototype.getContext = (() => null) as typeof HTMLCanvasElement.prototype.getContext;
