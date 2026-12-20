import { begin, observe, statePending, subscribe } from "@jeg/host";
import { waitCommand, cancelWait } from "@jeg/queue";

// Capture the operations that enforce scope and queue lifetime before mod code runs.
const freeze = Object.freeze;
const parse = JSON.parse;
const stringify = JSON.stringify;
const resolve = Promise.resolve.bind(Promise);
const NativePromise = Promise;
const isInteger = Number.isInteger;
const then = Function.call.bind(Promise.prototype.then);
const mapGet = Function.call.bind(Map.prototype.get);
const mapSet = Function.call.bind(Map.prototype.set);
const mapDelete = Function.call.bind(Map.prototype.delete);
const mapClear = Function.call.bind(Map.prototype.clear);
const mapEach = Function.call.bind(Map.prototype.forEach);

const jobs = new Map();
let count = 0;
let nextId = 0;
let dirty = false;
let checking = false;
let closing = false;
let closed = false;
let failed = false;
let failure;

function track(result, done) {
  then(resolve(result), done, error => {
    failed = true;
    failure = error;
  });
}

function schedule(delay, callback, effect, owner) {
  if (typeof callback !== "function") throw new TypeError("Expected a job callback");
  if (!isInteger(delay) || delay < 0 || delay > 60_000) {
    throw new RangeError("Expected a delay of 0–60000 ms");
  }
  if (count >= 8 || nextId >= 0xffff_ffff) throw new Error("Mod job limit exceeded");
  const id = ++nextId;
  mapSet(jobs, id, { id, delay: delay < 16 ? 16 : delay, callback, effect, owner });
  count++;
  return id;
}

function remove(id) {
  if (!mapDelete(jobs, id)) return false;
  count--;
  return true;
}

// Spawned tasks have no host callback scope. Only their sleeps enter the
// native scheduler, so an idle command listener never schedules a wakeup.
const tasks = new Map();
let taskCount = 0;

function cancelTask(id) {
  if (!mapDelete(tasks, id)) return false;
  taskCount--;
  cancelWait(id);
  mapEach(jobs, job => { if (job.owner === id) remove(job.id); });
  return true;
}

function spawn(callback) {
  if (typeof callback !== "function") throw new TypeError("Expected a task callback");
  if (checking) return 0;
  if (taskCount >= 8 || nextId >= 0xffff_ffff) throw new Error("Mod task limit exceeded");
  const id = ++nextId;
  const active = () => mapGet(tasks, id) === true;
  const task = freeze({
    get cancelled() { return !active(); },
    notify() { if (active()) dirty = true; },
    sleep(delay) {
      return new NativePromise(wake => {
        if (active()) schedule(delay, wake, undefined, id);
      });
    },
    nextCommand() {
      return new NativePromise(wake => {
        if (active()) waitCommand(id, wake);
      });
    },
  });
  mapSet(tasks, id, true);
  taskCount++;
  const result = then(resolve(), () => active() ? callback(task) : undefined);
  then(result, () => cancelTask(id), error => {
    if (cancelTask(id)) {
      failed = true;
      failure = error;
    }
  });
  return id;
}

export function setChecking(value) { checking = value; }

export function scope(context, phase, invoke, requests) {
  let active = true;
  const current = () => {
    if (!active) throw new Error("Mod callback context has expired");
  };
  const data = parse(context);
  const maySchedule = phase === "event" || phase === "init" || phase === "job";
  const cx = freeze({
    get visible() { current(); observe("visibility"); return data.visible === true; },
    get now() { current(); return data.now ?? 0; },
    subscribe(topic) { current(); subscribe(topic); },
    get checking() { current(); return checking; },
    notify() {
      current();
      if (phase !== "render") dirty = true;
    },
    after(delay, callback) {
      current();
      if (!maySchedule) throw new Error("Jobs are unavailable in this callback");
      return schedule(delay, callback);
    },
    spawn(callback) {
      current();
      if (!maySchedule) throw new Error("Jobs are unavailable in this callback");
      return spawn(callback);
    },
    task(callback) {
      return cx.after(0, callback);
    },
    effect(name, callback) {
      current();
      if (!maySchedule || checking) throw new Error("effect-disabled");
      if (typeof name !== "string" || !name.length || name.length > 128)
        throw new TypeError("Invalid effect name");
      return schedule(0, callback, name);
    },
    cancel(id) {
      current();
      if (!maySchedule) throw new Error("Jobs are unavailable in this callback");
      return cancelTask(id) || remove(id);
    },
  });

  let result;
  begin(data, requests, phase);
  try {
    result = invoke(cx);
  } finally {
    active = false;
    begin(undefined, undefined);
  }
  if (maySchedule && result !== undefined) track(result, undefined);
  return result;
}

export function fireJob(id, context, requests) {
  const job = mapGet(jobs, id);
  if (!job) return;
  remove(id);
  if (closing || job.owner !== undefined) job.callback();
  else if (job.effect) scope(context, "job", cx => job.callback(cx, parse(context).effectResult), requests);
  else scope(context, "job", job.callback, requests);
}

export function close(view) {
  closing = true;
  mapEach(tasks, (_, id) => cancelTask(id));
  mapClear(jobs);
  count = 0;
  let active = true;
  let result;
  try {
    result = view.close?.(freeze({
      sleep(delay) {
        if (!active) throw new Error("Mod close context has expired");
        if (!isInteger(delay) || delay < 0 || delay > 80) {
          throw new RangeError("Expected a close delay of 0–80 ms");
        }
        return new NativePromise(wake => schedule(delay, wake));
      },
    }));
  } finally {
    active = false;
  }
  track(result, () => { closed = true; });
}

export function pending(consume) {
  if (failed) throw failure;
  const queue = [];
  queue.toJSON = undefined;
  mapEach(jobs, ({ id, delay, effect }) => { queue[queue.length] = { id, delay, effect, toJSON: undefined }; });
  const { writes, topics } = statePending(consume);
  const result = stringify({ jobs: queue, dirty, closed, writes, topics, toJSON: undefined });
  if (consume) dirty = false;
  return result;
}
