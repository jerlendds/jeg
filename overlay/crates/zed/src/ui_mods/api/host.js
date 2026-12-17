// Only the driver and the public jeg module may import this module.
let snapshot;
let requests;

export function begin(data, eventRequests) {
  snapshot = data;
  requests = eventRequests;
}

export function diagnosticsSnapshot() {
  if (!snapshot?.diagnostics) throw new Error("diagnostics.read is not granted");
  return { ...snapshot.diagnostics };
}

export function run(command, args) {
  if (!requests) throw new Error("Commands must be called from a UI event");
  if (requests.length >= 4) throw new Error("Too many commands in this event");
  requests.push({ command, args });
}
