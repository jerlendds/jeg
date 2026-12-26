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

const requestScript = globalThis.requestMobileScript;
delete globalThis.requestMobileScript;
export const mobile = globalThis.readMobileFile ? Object.freeze({
  runScript(name, input = null, interval = 0) {
    if (!/^[A-Za-z0-9_-]{1,64}\.(py|sh)$/.test(name)) throw Error("Expected a .py or .sh filename");
    if (!Number.isInteger(interval) || (interval !== 0 && (interval < 5 || interval > 86400)))
      throw Error("Use 0 or 5–86400 seconds");
    if (!requestScript) return false;
    requestScript(name, JSON.stringify({input: JSON.stringify(input), interval}));
    return true;
  },
  stopScript() { if (requestScript) requestScript("", "{}"); },
  read: globalThis.readMobileFile,
  write: globalThis.writeMobileFile,
  panes: JSON.parse(globalThis.desktopPanes)
}) : null;
delete globalThis.readMobileFile;
delete globalThis.writeMobileFile;
delete globalThis.desktopPanes;

// A launch-scoped snapshot. Only the Workbench can authorize a send.
const sharedThreads = freeze(parse(globalThis.agentThreads || "[]").map(freeze));
const requestMessage = globalThis.requestAgentMessage;
delete globalThis.agentThreads;
delete globalThis.requestAgentMessage;
export const agents = freeze({
  list() { return sharedThreads; },
  send(id, text) {
    if (!requestMessage || !sharedThreads.some(t => t.id === id))
      throw new Error("Share this conversation from the launcher first");
    if (typeof text !== "string" || !text.trim() || text.length > 4096)
      throw new Error("Expected 1–4096 characters");
    requestMessage(id, text);
  }
});
