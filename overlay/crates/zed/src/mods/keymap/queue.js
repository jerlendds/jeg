// One module instance per VM. Keep strings until consumed so each receiver
// owns its decoded object. Capture intrinsics before evaluating the mod.
const parse = JSON.parse;
const push = Function.call.bind(Array.prototype.push);
const shift = Function.call.bind(Array.prototype.shift);
const queue = [];

const waiters = [];
const splice = Function.call.bind(Array.prototype.splice);

export function waitCommand(id, wake) {
  if (queue.length) return wake(nextCommand());
  for (let i = 0; i < waiters.length; i++) {
    if (waiters[i].id === id) throw new Error("Already waiting for a command");
  }
  push(waiters, { id, wake });
}

export function cancelWait(id) {
  for (let i = 0; i < waiters.length; i++) {
    if (waiters[i].id === id) {
      splice(waiters, i, 1);
      return;
    }
  }
}

export function enqueue(payload) {
  if (waiters.length) {
    shift(waiters).wake(parse(payload));
    return;
  }
  if (queue.length === 32) shift(queue);
  push(queue, payload);
}

export function nextCommand() {
  return queue.length ? parse(shift(queue)) : null;
}
