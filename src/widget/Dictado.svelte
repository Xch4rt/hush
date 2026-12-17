<script lang="ts">
  // Concept 04 "Dictado": the floating dictation panel. Purely presentational:
  // everything comes in through props and leaves through callbacks, so the
  // dev gallery, component tests and the real widget render the same thing.
  import type { ErrorAction, Layout, WidgetAction, WidgetState } from '../lib/ipc';
  import type { MessageKey, Translate } from '../lib/i18n';
  import { formatElapsed } from '../lib/time';
  import Waveform from './Waveform.svelte';

  interface Props {
    state: WidgetState;
    layout: Layout;
    levels: readonly number[];
    /** Timer value to display (already extrapolated by the caller). */
    elapsedMs: number;
    t: Translate;
    frozen?: boolean;
    reducedMotion?: boolean;
    /** Play the success/cancel exit and report `onSettled`. Off in the gallery. */
    autoExit?: boolean;
    onAction?: (action: WidgetAction) => void;
    onSettled?: (sessionId: number) => void;
    onDragStart?: () => void;
  }

  let {
    state: s,
    layout,
    levels,
    elapsedMs,
    t,
    frozen = false,
    reducedMotion = false,
    autoExit = true,
    onAction = () => {},
    onSettled = () => {},
    onDragStart = () => {},
  }: Props = $props();

  const LINE = 23;
  const SUCCESS_HOLD_MS = 900;
  const EXIT_MS = 150;
  const NO_SPEECH_MS = 1800;

  const hasText = $derived(s.committed.length + s.tentative.length > 0);
  const isError = $derived(s.phase === 'error' && s.error !== null);
  const isSuccess = $derived(s.phase === 'success');
  const busy = $derived(s.phase === 'finalizing' || s.phase === 'delivering');
  const controls = $derived(['preparing', 'recording', 'paused', 'finalizing', 'delivering'].includes(s.phase));
  const waveMode = $derived(
    s.phase === 'recording' || s.phase === 'preparing'
      ? 'live'
      : s.phase === 'paused'
        ? 'paused'
        : busy
          ? 'finalizing'
          : 'static',
  );

  const placeholder = $derived.by((): MessageKey | null => {
    if (hasText) return null;
    switch (s.phase) {
      case 'preparing':
        return 'w.preparing';
      case 'recording':
        return 'w.listening';
      case 'paused':
        return 'w.paused';
      case 'finalizing':
      case 'delivering':
        return 'w.finalizing';
      default:
        return null;
    }
  });

  // Polite announcement: phase-level only, never transcript fragments.
  const announcement = $derived.by((): string => {
    if (isError && s.error) return t(`w.err.${s.error.kind}`);
    if (isSuccess && s.outcome) return t(`w.outcome.${s.outcome}`);
    switch (s.phase) {
      case 'preparing':
        return t('w.preparing');
      case 'recording':
        return t('w.listening').replace('…', '');
      case 'paused':
        return t('w.paused');
      case 'finalizing':
      case 'delivering':
        return t('w.finalizing').replace('…', '');
      case 'cancelled':
        return t('w.cancelled');
      default:
        return '';
    }
  });

  const showBody = $derived(layout.showPreview || isError);
  const showText = $derived(layout.showPreview && (hasText || placeholder !== null));

  // ---- line measurement & scroll-to-end ---------------------------------
  let viewport: HTMLDivElement | undefined = $state();
  let textEl: HTMLParagraphElement | undefined = $state();
  let lines = $state(1);

  $effect(() => {
    const el = textEl;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      const h = el.getBoundingClientRect().height;
      lines = Math.min(3, Math.max(1, Math.round(h / LINE)));
      const vp = viewport;
      if (vp) {
        const top = Math.max(0, vp.scrollHeight - 3 * LINE);
        vp.scrollTo({ top, behavior: frozen || reducedMotion ? 'auto' : 'smooth' });
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  });

  const bodyHeight = $derived.by(() => {
    if (isError) {
      const held = layout.showPreview && hasText ? LINE + 8 : 0;
      return held + 28;
    }
    return showText ? lines * LINE : 0;
  });

  // ---- exit animations, auto-dismiss -----------------------------------
  let leaving: 'fade' | 'contract' | null = $state(null);

  $effect(() => {
    const id = s.sessionId;
    const phase = s.phase;
    const kind = s.error?.kind;
    leaving = null;
    if (!autoExit) return;
    const timers: ReturnType<typeof setTimeout>[] = [];
    const exit = (style: 'fade' | 'contract', delay: number) => {
      timers.push(
        setTimeout(() => {
          leaving = style;
          timers.push(setTimeout(() => onSettled(id), EXIT_MS));
        }, delay),
      );
    };
    if (phase === 'success') exit('fade', SUCCESS_HOLD_MS);
    else if (phase === 'cancelled') exit('contract', 0);
    else if (phase === 'error' && kind === 'noSpeech') {
      timers.push(setTimeout(() => onAction('dismiss'), NO_SPEECH_MS));
    }
    return () => timers.forEach(clearTimeout);
  });

  function actionLabel(a: ErrorAction): string {
    if (a === 'retry' && s.retryTarget) return t('w.action.retryIn', { target: s.retryTarget });
    return t(`w.action.${a}`);
  }

  function onPointerDown(e: MouseEvent) {
    if (e.button !== 0) return;
    const target = e.target as Element | null;
    if (target?.closest('button, .text')) return;
    e.preventDefault();
    onDragStart();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  class="panel"
  class:opaque={layout.reduceTransparency}
  class:frozen
  class:fade={leaving === 'fade'}
  class:contract={leaving === 'contract'}
  aria-label={t('w.region')}
  style:width="{layout.width}px"
  data-phase={s.phase}
  onmousedown={onPointerDown}
>
  <div class="sr-only" role="status" aria-live="polite">{announcement}</div>

  <div class="top">
    <Waveform {levels} mode={waveMode} {frozen} {reducedMotion} />
    {#if isError && s.error}
      <span class="message" class:soft={s.error.kind === 'noSpeech'}>{t(`w.err.${s.error.kind}`)}</span>
    {:else}
      <span class="timer" class:dim={!s.running}>{formatElapsed(elapsedMs)}</span>
    {/if}
    <span class="spacer"></span>
    {#if isSuccess && s.outcome}
      <span class="done">
        <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
          <circle cx="10" cy="10" r="10" fill="rgba(74,222,128,.18)" />
          <path d="M6 10.4l2.6 2.6L14 7.6" fill="none" stroke="#4ADE80" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        {t(`w.outcome.${s.outcome}`)}{#if s.sendRefused}<span class="hint">{t('w.notSent')}</span>{/if}
      </span>
    {:else if controls}
      <div class="buttons">
        <button
          type="button"
          class="round"
          aria-label={s.phase === 'paused' ? t('w.resume') : t('w.pause')}
          disabled={busy}
          onclick={() => onAction('togglePause')}
        >
          {#if s.phase === 'paused'}
            <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
              <path d="M5.2 3.3c0-.8.9-1.3 1.6-.9l6.1 3.9c.7.4.7 1.4 0 1.8L6.8 12c-.7.4-1.6-.1-1.6-.9z" fill="currentColor" />
            </svg>
          {:else}
            <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
              <rect x="3.6" y="2.8" width="3" height="10.4" rx="1.3" fill="currentColor" />
              <rect x="9.4" y="2.8" width="3" height="10.4" rx="1.3" fill="currentColor" />
            </svg>
          {/if}
        </button>
        <button type="button" class="round" aria-label={t('w.stop')} disabled={busy} onclick={() => onAction('finish')}>
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
            <rect x="3" y="3" width="10" height="10" rx="2.4" fill="currentColor" />
          </svg>
        </button>
      </div>
    {/if}
  </div>

  {#if showBody}
    <div class="sep" aria-hidden="true"></div>
    <div class="body" style:height="{bodyHeight}px" data-lines={lines}>
      {#if isError && s.error}
        {#if layout.showPreview && hasText}
          <p class="text held" aria-live="off">{s.committed}{s.committed && s.tentative ? ' ' : ''}{s.tentative}</p>
        {/if}
        <div class="actions">
          {#each s.error.actions as a, i (a)}
            <button type="button" class="pill" class:primary={i === 0 && a !== 'dismiss'} onclick={() => onAction(a)}>
              {actionLabel(a)}
            </button>
          {/each}
        </div>
      {:else if showText}
        <div class="viewport" bind:this={viewport} aria-live="off">
          <p class="text" bind:this={textEl}>
            {#if placeholder}
              <span class="placeholder">{t(placeholder)}</span>
            {:else}
              <span class="committed">{s.committed}{s.committed && s.tentative ? ' ' : ''}</span><span class="tentative"
                >{s.tentative}</span
              >{#if s.phase === 'recording'}<span class="caret" class:still={reducedMotion || frozen}></span>{/if}
            {/if}
          </p>
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .panel {
    --ink: #f6f5fa;
    position: relative;
    box-sizing: border-box;
    max-width: 100%;
    padding: 14px 20px;
    border-radius: 25px;
    corner-shape: squircle;
    background: rgba(32, 32, 39, 0.86);
    -webkit-backdrop-filter: blur(24px) saturate(1.4);
    backdrop-filter: blur(24px) saturate(1.4);
    box-shadow:
      inset 0 0 0 1px rgba(255, 255, 255, 0.16),
      0 10px 28px rgba(0, 0, 0, 0.28);
    color: var(--ink);
    font-family: -apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif;
    -webkit-font-smoothing: antialiased;
    transform-origin: 50% 100%;
    animation: enter 180ms cubic-bezier(0.2, 0.8, 0.2, 1) both;
    transition:
      opacity 150ms ease,
      transform 150ms ease;
  }
  .panel.opaque {
    background: #24242b;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
  .panel.fade {
    opacity: 0;
  }
  .panel.contract {
    opacity: 0;
    transform: scale(0.97);
  }
  .panel.frozen,
  .panel.frozen * {
    animation: none !important;
    transition: none !important;
  }
  @keyframes enter {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.97);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
  @keyframes fade-in {
    from {
      opacity: 0;
    }
  }

  .top {
    display: flex;
    align-items: center;
    height: 36px;
    gap: 0;
  }
  .top :global(.wave) {
    margin-left: 6px;
  }
  .timer {
    margin-left: 20px;
    font-size: 16px;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.01em;
    color: rgba(246, 245, 250, 0.9);
  }
  .message {
    margin-left: 18px;
    font-size: 14px;
    font-weight: 500;
    color: #fda4af;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .message.soft {
    color: rgba(246, 245, 250, 0.75);
  }
  .spacer {
    flex: 1;
  }
  .buttons {
    display: flex;
    gap: 10px;
    flex: none;
  }
  .round {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.12);
    color: #fff;
    cursor: default;
    transition: background-color 120ms ease;
  }
  .round:hover {
    background: rgba(255, 255, 255, 0.18);
  }
  .round:active {
    background: rgba(255, 255, 255, 0.24);
  }
  .round:disabled {
    opacity: 0.45;
  }
  .round:focus-visible,
  .pill:focus-visible {
    outline: 2px solid #a78bfa;
    outline-offset: 2px;
  }
  .round:focus:not(:focus-visible),
  .pill:focus:not(:focus-visible) {
    outline: none;
  }
  .done {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 15px;
    font-weight: 500;
    color: #4ade80;
    animation: fade-in 120ms ease both;
  }
  .hint {
    color: rgba(246, 245, 250, 0.6);
    font-weight: 400;
  }

  /* One physical pixel, white 12 %, 10pt of air each side. */
  .sep {
    height: 1px;
    margin: 10px -8px;
    background: rgba(255, 255, 255, 0.12);
    transform: scaleY(calc(1 / var(--dpr, 1)));
    transform-origin: 50% 50%;
  }
  .body {
    overflow: hidden;
    transition: height 160ms ease;
  }
  .viewport {
    max-height: 69px;
    overflow: hidden;
  }
  .text {
    margin: 0;
    font-size: 17px;
    line-height: 23px;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .text.held {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-bottom: 8px;
  }
  .tentative {
    opacity: 0.6;
  }
  .placeholder {
    color: rgba(246, 245, 250, 0.45);
  }
  .caret {
    display: inline-block;
    width: 2px;
    height: 20px;
    margin-left: 3px;
    vertical-align: -4px;
    border-radius: 1px;
    background: #a78bfa;
    animation: blink 1.1s ease-in-out infinite;
  }
  .caret.still {
    animation: none;
  }
  @keyframes blink {
    0%,
    45% {
      opacity: 1;
    }
    60%,
    85% {
      opacity: 0.2;
    }
    100% {
      opacity: 1;
    }
  }
  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: nowrap;
    overflow: hidden;
  }
  .pill {
    flex: none;
    height: 28px;
    padding: 0 12px;
    border: 0;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.12);
    color: var(--ink);
    font: 500 13px/28px -apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, sans-serif;
    cursor: default;
    white-space: nowrap;
  }
  .pill:hover {
    background: rgba(255, 255, 255, 0.18);
  }
  .pill:active {
    background: rgba(255, 255, 255, 0.24);
  }
  .pill.primary {
    background: rgba(167, 139, 250, 0.32);
  }
  .pill.primary:hover {
    background: rgba(167, 139, 250, 0.42);
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  @media (prefers-reduced-motion: reduce) {
    .panel {
      animation-name: fade-in;
    }
    .panel.contract {
      transform: none;
    }
    .caret {
      animation: none;
    }
    .body {
      transition: none;
    }
  }
  @media (prefers-reduced-transparency: reduce) {
    .panel {
      background: #24242b;
      -webkit-backdrop-filter: none;
      backdrop-filter: none;
    }
  }
  @media (prefers-contrast: more) {
    .panel {
      background: #1c1c22;
      box-shadow:
        inset 0 0 0 1px rgba(255, 255, 255, 0.45),
        0 10px 28px rgba(0, 0, 0, 0.28);
    }
    .sep {
      background: rgba(255, 255, 255, 0.35);
    }
    .tentative {
      opacity: 0.8;
    }
    .placeholder {
      color: rgba(246, 245, 250, 0.7);
    }
  }
</style>
