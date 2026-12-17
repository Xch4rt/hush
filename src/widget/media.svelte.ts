/** Reactive `matchMedia` flag (false where matchMedia is unavailable). */
export function mediaFlag(query: string): { readonly value: boolean } {
  const mq = typeof window !== 'undefined' && window.matchMedia ? window.matchMedia(query) : null;
  let value = $state(mq?.matches ?? false);
  mq?.addEventListener('change', (e) => (value = e.matches));
  return {
    get value() {
      return value;
    },
  };
}
