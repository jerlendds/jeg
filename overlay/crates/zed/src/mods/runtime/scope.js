import { begin, call, observe, statePending, subscribe } from "@jeg/host";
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
let nextFocus = 0;
function focus_handle() {
  const id = ++nextFocus;
  let revision = 0;
  return freeze({
    id,
    get revision() { return revision; },
    focus() {
      if (rendering) throw new Error("Request focus outside render");
      revision++;
      dirty = true;
    }
  });
}
let initialized = false;
let rendering = false;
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
  if (phase === "init") initialized = true;
  let active = true;
  const current = () => {
    if (!active) throw new Error("Mod callback context has expired");
  };
  const data = parse(context);
  const maySchedule = phase === "event" || phase === "init" || phase === "job";
  const cx = freeze({
    focus_handle() { current(); return focus_handle(); },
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
  rendering = phase === "render";
  try {
    result = invoke(cx);
  } finally {
    active = false;
    rendering = false;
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
  mapEach(folders, group => mapEach(group.listeners, listener => listener.cancel()));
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

// Only named profiles can reach the native effect runner.
export function execute(name, ...extra) {
  return new NativePromise((done, reject) => {
    if (checking || closing || rendering || !initialized) throw new Error("effect-disabled");
    if (extra.length || typeof name !== "string" || !name.length || name.length > 128)
      throw new TypeError("Expected one approved effect name");
    schedule(0, (_, result) => {
      if (result.error) reject(new Error(result.error));
      else done(result);
    }, name);
  });
}

const folders = new Map();
let subscribers = 0;

function changes(path, before, after) {
  const paths = [];
  for (const name of new Set([...Object.keys(before), ...Object.keys(after)])) {
    if (stringify(before[name]) === stringify(after[name])) continue;
    if (paths.length === 32) return [path];
    paths.push(path ? path + "/" + name : name);
  }
  return paths;
}

export function watchFolder(path) {
  let cancel = () => {};
  const promise = new NativePromise((done, reject) => {
    if (checking || closing || rendering || !initialized) throw new Error("watch-disabled");
    if (typeof path !== "string") throw new TypeError("Expected a project folder");
    if (subscribers >= 64) throw new Error("Folder subscriber limit exceeded");
    let group = mapGet(folders, path);
    if (!group) {
      group = { listeners: new Map() };
      const poll = async () => {
        const result = await call("files.watch", { path });
        if (mapGet(folders, path) !== group) return;
        if (!result.ok) {
          mapEach(group.listeners, listener => listener.fail(result.error));
          return;
        }
        if (group.previous) {
          const paths = changes(path, group.previous, result.value);
          if (paths.length) {
            mapEach(group.listeners, listener => listener.finish([...paths]));
            return;
          }
        }
        group.previous = result.value;
        try {
          group.job = schedule(1000, poll);
        } catch (error) {
          mapEach(group.listeners, listener => listener.fail(error));
        }
      };
      group.job = schedule(0, poll);
      mapSet(folders, path, group);
    }
    function release() {
      if (!mapDelete(group.listeners, done)) return false;
      subscribers--;
      if (!group.listeners.size) {
        remove(group.job);
        mapDelete(folders, path);
      }
      return true;
    }
    function finish(paths) { if (release()) done(paths); }
    cancel = () => finish([]);
    mapSet(group.listeners, done, {
      cancel, finish, fail(error) { if (release()) reject(error); },
    });
    subscribers++;
  });
  promise.cancel = cancel;
  return promise;
}
