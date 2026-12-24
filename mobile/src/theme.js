// Only the public appearance snapshot crosses into a view. In particular,
// the view never receives the theme path, the catalog or a filesystem API.
const parse = JSON.parse;
const freeze = Object.freeze;
let current;
function apply(encoded) {
  const next = parse(encoded);
  freeze(next.colors);
  current = freeze(next);
}
apply(globalThis.initialTheme);
delete globalThis.initialTheme;

export function theme() { return current.colors; }
export function snapshot(topic) {
  if (topic === "theme") return current;
  if (topic === "settings") return settings();
  throw new Error("Snapshot unavailable on mobile: " + topic);
}
export function settings() {
  return { dark: current.appearance === "dark", uiFontSize: 15, bufferFontSize: 14 };
}
globalThis.applyTheme = apply;
