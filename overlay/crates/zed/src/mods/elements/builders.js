// Keep only entries used in the last successful render. Dependencies must
// include captured event state. The driver still validates the whole output
// and assigns fresh callback indices even for reused elements.
let committed = new Map();
let building;
export function withCache(render) {
  building = new Map();
  try {
    const result = render();
    committed = building;
    return result;
  } finally {
    building = undefined;
  }
}

function reuse(key, version, build, itemVersion) {
  if (!building) throw new Error("Expected a render");
  if (building.has(key)) throw new Error("Duplicate memo key");
  if (building.size >= 2048) throw new RangeError("Too many cached elements");
  building.set(key, null);
  const old = committed.get(key);
  const entry = old && Object.is(old.version, version) && Object.is(old.itemVersion, itemVersion)
    ? old : { version, itemVersion, element: build() };
  building.set(key, entry);
  return entry.element;
}

export function memo(key, version, build) {
  if (typeof key !== "string" || !key || key.length > 256 || typeof build !== "function")
    throw new TypeError("Expected a memo key and builder");
  return reuse("memo:" + key, version, build);
}

// Metrics are replaced at the beginning of each render, scoped to one VM.
let metrics = {};
export function updateMetrics(json) { metrics = JSON.parse(json); }

let nextScroll = 0;
export class ScrollHandle {
  static new() { return new ScrollHandle("scroll-" + ++nextScroll); }
  scroll_to_item(index) { this.scrollToItem(index); }
  scroll_to(x, y) { this.scrollTo(x, y); }
  offset() { const { x, y } = this.metrics(); return { x, y }; }
  viewport_size() { const { width, height } = this.metrics(); return { width, height }; }
  content_size() {
    const { width, height, maxX, maxY } = this.metrics();
    return { width: width + maxX, height: height + maxY };
  }
  constructor(id) {
    if (typeof id !== "string" || !id || id.length > 256) throw new TypeError("Expected a scroll id");
    this.id = id;
  }
  metrics() {
    return Object.freeze(Object.hasOwn(metrics, this.id) ? metrics[this.id] :
      { x: 0, y: 0, maxX: 0, maxY: 0, width: 0, height: 0 });
  }
  scrollTo(x, y) {
    if (![x, y].every(n => Number.isFinite(n) && n >= 0 && n <= 8000000)) throw new RangeError("Invalid offset");
    this.target = { x, y };
  }
  scrollToItem(item) {
    if (!Number.isInteger(item) || item < 0 || item >= 100000) throw new RangeError("Invalid item");
    this.target = { item };
  }
}

// Build once per data change. Scrolling only searches the prefix sums.
export class RowHeights {
  #offsets = [0];
  constructor(heights) {
    if (!Array.isArray(heights) || heights.length > 100000) throw new RangeError("Invalid row count");
    let total = 0;
    for (const h of heights) {
      if (!Number.isFinite(h) || h < 1 || h > 10000 || (total += h) > 8000000)
        throw new RangeError("Invalid row height or list extent");
      this.#offsets.push(total);
    }
  }
  get length() { return this.#offsets.length - 1; }
  offset(i) { return this.#offsets[i]; }
}

function firstVisible(count, top, y) {
  let lo = 0, hi = count;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (top(mid + 1) <= y) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

export function list(div, handle, count, size, viewport, row, revision, options = {}) {
  const { axis = "y", overscan = 0, key, itemRevision } = options;
  const horizontal = axis === "x";
  if ((!horizontal && axis !== "y") || !Number.isInteger(overscan) || overscan < 0 || overscan > 256 ||
      (key !== undefined && typeof key !== "function") ||
      (itemRevision !== undefined && typeof itemRevision !== "function"))
    throw new RangeError("Invalid list options");
  const variable = size instanceof RowHeights;
  if (!(handle instanceof ScrollHandle) || !Number.isInteger(count) || count < 0 || count > 100000 ||
      (variable ? count !== size.length :
        !Number.isFinite(size) || size < 1 || size > 10000 ||
        count * size > 8000000 || Math.ceil(viewport / size) > 255) ||
      !Number.isFinite(viewport) || viewport <= 0 || viewport > 10000 ||
      typeof row !== "function") throw new RangeError("Invalid list dimensions or renderer");
  const start = variable ? i => size.offset(i) : i => i * size;
  const extent = start(count);
  const root = div().track_scroll(handle).flex_none().overflow_hidden();
  root.column = !horizontal;
  if (horizontal) root.w(viewport);
  else root.h(viewport);
  root.rows = () => {
    const item = handle.target?.item;
    const offset = item === undefined ? handle.target?.[axis] ?? handle.metrics()[axis] : start(Math.min(count, item));
    const position = Math.max(0, Math.min(offset, extent - viewport));
    if (handle.target) handle.scrollTo(horizontal ? position : 0, horizontal ? 0 : position);
    let first = firstVisible(count, start, position);
    let end = first;
    while (end < count && start(end) < position + viewport) {
      if (++end - first > 256) throw new RangeError("Too many visible rows");
    }
    first = Math.max(0, first - overscan);
    end = Math.min(count, end + overscan);
    if (end - first > 256) throw new RangeError("Too many rows including overscan");
    const content = div().flex_none();
    if (horizontal) content.horizontalExtent = extent;
    else content.extent = extent;
    const keys = new Set();
    for (let i = first; i < end; i++) {
      const id = key ? key(i) : String(i);
      if (typeof id !== "string" || !id || id.length > 252 || keys.has(id))
        throw new Error("Invalid or duplicate list key");
      keys.add(id);
      const child = revision === undefined && !itemRevision ? row(i) :
        reuse("row:" + JSON.stringify([handle.id, axis, id]), revision, () => row(i), itemRevision?.(i));
      const length = start(i + 1) - start(i);
      const cell = div().id("row-" + id).absolute().overflow_hidden().child(child);
      if (horizontal) {
        cell.w(length).h("100%");
        cell.rowLeft = start(i);
      } else {
        cell.w("100%").h(length);
        cell.rowTop = start(i);
      }
      content.child(cell);
    }
    return [content];
  };
  return root;
}
