// The theme snapshot excludes host paths. Synced screens also receive scoped storage.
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

export const mobile = globalThis.readMobileFile ? Object.freeze({
  read: globalThis.readMobileFile,
  write: globalThis.writeMobileFile,
  panes: JSON.parse(globalThis.desktopPanes)
}) : null;
delete globalThis.readMobileFile;
delete globalThis.writeMobileFile;
delete globalThis.desktopPanes;
