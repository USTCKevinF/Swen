// Only native UI labels and chrome depend on this hint. The OS-specific
// credential store and shortcut registration are selected by Rust.
export const isWindows = /^Win/i.test(globalThis.navigator?.platform ?? '')
