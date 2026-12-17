// Conversion between keyboard events and the `global-hotkey` accelerator
// syntax used by the backend (e.g. `Alt+Space`, `Alt+Shift+Enter`, `Alt+KeyP`).

const MODIFIER_CODES = /^(Shift|Control|Alt|Meta|OS|Fn|CapsLock)/;

export interface KeyLike {
  code: string;
  altKey: boolean;
  shiftKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
}

/** Accelerator for a key event, or null while only modifiers are held. */
export function accelerator(e: KeyLike): string | null {
  if (!e.code || MODIFIER_CODES.test(e.code)) return null;
  const parts: string[] = [];
  if (e.ctrlKey) parts.push('Control');
  if (e.altKey) parts.push('Alt');
  if (e.shiftKey) parts.push('Shift');
  if (e.metaKey) parts.push('Super');
  parts.push(e.code);
  return parts.join('+');
}

const SYMBOLS: Record<string, string> = {
  control: '⌃',
  ctrl: '⌃',
  alt: '⌥',
  option: '⌥',
  shift: '⇧',
  super: '⌘',
  cmd: '⌘',
  command: '⌘',
};

/** Human-readable form, e.g. `Alt+Shift+Enter` → `⌥ ⇧ Return`. */
export function prettyShortcut(acc: string, locale: 'es' | 'en' = 'es'): string {
  const names: Record<string, string> = {
    Space: locale === 'es' ? 'Espacio' : 'Space',
    Enter: 'Return',
    Escape: 'Esc',
    Backspace: '⌫',
    Tab: '⇥',
    ArrowUp: '↑',
    ArrowDown: '↓',
    ArrowLeft: '←',
    ArrowRight: '→',
  };
  return acc
    .split('+')
    .map((p) => SYMBOLS[p.toLowerCase()] ?? names[p] ?? p.replace(/^Key(?=[A-Z]$)/, '').replace(/^Digit(?=\d$)/, ''))
    .join(' ');
}
