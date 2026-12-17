import { diagnosticsSnapshot, run } from "@jeg/host";

export const diagnostics = Object.freeze({ summary: diagnosticsSnapshot });
export const commands = Object.freeze({ run });
export { run };
