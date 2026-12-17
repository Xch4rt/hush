/** Format a duration as m:ss, or h:mm:ss from one hour on. */
export function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = String(s).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

/**
 * Extrapolated session clock: the backend sends `elapsedMs` + `running`; the
 * view adds the local monotonic time since that sample while running.
 */
export class SessionClock {
  private base = 0;
  private at = 0;
  private running = false;

  constructor(private readonly now: () => number = () => performance.now()) {}

  sync(elapsedMs: number, running: boolean): void {
    this.base = elapsedMs;
    this.at = this.now();
    this.running = running;
  }

  read(): number {
    return this.running ? this.base + (this.now() - this.at) : this.base;
  }

  get isRunning(): boolean {
    return this.running;
  }
}
