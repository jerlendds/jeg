import { call, diagnosticsSnapshot, listCommands, run, snapshotTopic } from "@jeg/host";

export const diagnostics = Object.freeze({ summary: diagnosticsSnapshot });
export const commands = Object.freeze(Object.assign(listCommands, { run, call }));
export { snapshotTopic as snapshot };
export function layout() { return snapshotTopic("layouts")?.authored ?? null; }
export { run };

export { localStorage, props, shared, setShared, removeShared } from "@jeg/host";
