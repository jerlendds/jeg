// One module instance per VM. Keep strings until consumed so each receiver
// owns its decoded object. Capture intrinsics before evaluating the mod.
const parse = JSON.parse;
const push = Function.call.bind(Array.prototype.push);
const shift = Function.call.bind(Array.prototype.shift);
const queue = [];

export function enqueue(payload) {
  if (queue.length === 32) shift(queue);
  push(queue, payload);
}

export function nextCommand() {
  return queue.length ? parse(shift(queue)) : null;
}
