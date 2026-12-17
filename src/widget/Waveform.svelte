<script lang="ts">
  // Canvas waveform driven by real microphone levels. A rAF loop eases each
  // bar toward its target (attack 35 ms / decay 160 ms) and stops as soon as
  // the bars settle, the panel is hidden or nothing is moving.
  import { BAR_COUNT, BAR_W, MIN_BAR, WAVE_H, WAVE_W, approach, targetHeights } from './waveform';

  type Mode = 'live' | 'paused' | 'finalizing' | 'static';

  interface Props {
    levels: readonly number[];
    mode: Mode;
    /** Deterministic rendering for screenshots: no rAF, no easing. */
    frozen?: boolean;
    reducedMotion?: boolean;
  }

  let { levels, mode, frozen = false, reducedMotion = false }: Props = $props();

  let canvas: HTMLCanvasElement | undefined = $state();
  const heights: number[] = Array.from({ length: BAR_COUNT }, () => MIN_BAR);
  let raf = 0;
  let last = 0;
  let sweepStart = 0;

  const targets = $derived(targetHeights(levels));
  const sweeping = $derived(mode === 'finalizing' && !reducedMotion);

  function draw(sweepT: number | null) {
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const w = Math.round(WAVE_W * dpr);
    const h = Math.round(WAVE_H * dpr);
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, WAVE_W, WAVE_H);

    const grad = ctx.createLinearGradient(0, 0, WAVE_W, 0);
    grad.addColorStop(0, '#A78BFA');
    grad.addColorStop(1, '#D68BFA');
    const pitch = (WAVE_W - BAR_W) / (BAR_COUNT - 1);
    // Moving highlight centre while finalizing (pt along the canvas).
    const glowX = sweepT === null ? null : -16 + sweepT * (WAVE_W + 32);

    for (let i = 0; i < BAR_COUNT; i++) {
      const bh = Math.max(MIN_BAR, Math.min(WAVE_H, heights[i] ?? MIN_BAR));
      const x = i * pitch;
      const y = (WAVE_H - bh) / 2;
      ctx.beginPath();
      ctx.roundRect(x, y, BAR_W, bh, BAR_W / 2);
      ctx.fillStyle = grad;
      ctx.fill();
      if (glowX !== null) {
        const d = (x + BAR_W / 2 - glowX) / 12;
        const k = Math.exp(-d * d);
        if (k > 0.02) {
          ctx.save();
          ctx.shadowColor = `rgba(196, 160, 255, ${0.9 * k})`;
          ctx.shadowBlur = 6;
          ctx.fillStyle = `rgba(245, 236, 255, ${0.85 * k})`;
          ctx.fill();
          ctx.restore();
        }
      }
    }
  }

  function settled(): boolean {
    return heights.every((v, i) => Math.abs(v - (targets[i] ?? MIN_BAR)) < 0.05);
  }

  function frame(now: number) {
    raf = 0;
    const dt = last ? Math.min(64, now - last) : 16;
    last = now;
    if (mode === 'live') {
      for (let i = 0; i < BAR_COUNT; i++) heights[i] = approach(heights[i] ?? MIN_BAR, targets[i] ?? MIN_BAR, dt);
    }
    const sweepT = sweeping ? ((now - sweepStart) % 1400) / 1400 : null;
    draw(sweepT);
    const moving = mode === 'live' && !settled();
    if ((moving || sweeping) && !document.hidden) raf = requestAnimationFrame(frame);
    else last = 0;
  }

  function kick() {
    if (!raf && typeof requestAnimationFrame === 'function') raf = requestAnimationFrame(frame);
  }

  $effect(() => {
    // Re-run whenever targets, mode or canvas change.
    void targets;
    void canvas;
    if (frozen || mode === 'static') {
      // Deterministic: snap to targets (static keeps whatever was shown last).
      if (frozen) for (let i = 0; i < BAR_COUNT; i++) heights[i] = targets[i] ?? MIN_BAR;
      draw(frozen && mode === 'finalizing' && !reducedMotion ? 0.45 : null);
      return;
    }
    if (sweeping && !sweepStart) sweepStart = performance.now();
    if (!sweeping) sweepStart = 0;
    kick();
  });

  $effect(() => {
    const onVis = () => {
      if (!document.hidden && !frozen) kick();
    };
    document.addEventListener('visibilitychange', onVis);
    return () => {
      document.removeEventListener('visibilitychange', onVis);
      if (raf) cancelAnimationFrame(raf);
      raf = 0;
    };
  });
</script>

<canvas
  bind:this={canvas}
  class="wave"
  class:dim={mode === 'paused'}
  style:width="{WAVE_W}px"
  style:height="{WAVE_H}px"
  data-samples={levels.length}
  aria-hidden="true"
></canvas>

<style>
  .wave {
    display: block;
    flex: none;
    transition: opacity 160ms ease;
  }
  .dim {
    opacity: 0.4;
  }
</style>
