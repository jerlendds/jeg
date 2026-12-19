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

function reuse(key, version, build) {
  if (!building) throw new Error("Expected a render");
  if (building.has(key)) throw new Error("Duplicate memo key");
  if (building.size >= 2048) throw new RangeError("Too many cached elements");
  building.set(key, null);
  const old = committed.get(key);
  const entry = old && Object.is(old.version, version) ? old : { version, element: build() };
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

export class ScrollHandle {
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

export function list(div, handle, count, rowHeight, height, row, revision) {
  const variable = rowHeight instanceof RowHeights;
  if (!(handle instanceof ScrollHandle) || !Number.isInteger(count) || count < 0 || count > 100000 ||
      (variable ? count !== rowHeight.length :
        !Number.isFinite(rowHeight) || rowHeight < 1 || rowHeight > 10000 ||
        count * rowHeight > 8000000 || Math.ceil(height / rowHeight) > 255) ||
      !Number.isFinite(height) || height <= 0 || height > 10000 ||
      typeof row !== "function") throw new RangeError("Invalid list dimensions or renderer");
  const top = variable ? i => rowHeight.offset(i) : i => i * rowHeight;
  const extent = top(count);
  const root = div().track_scroll(handle).h(height).flex_none().overflow_hidden();
  root.column = true;
  root.rows = () => {
    const item = handle.target?.item;
    const offset = item === undefined ? handle.target?.y ?? handle.metrics().y : top(Math.min(count, item));
    const y = Math.max(0, Math.min(offset, extent - height));
    if (handle.target) handle.scrollTo(0, y);
    const first = firstVisible(count, top, y);
    let end = first;
    while (end < count && top(end) < y + height) {
      if (++end - first > 256) throw new RangeError("Too many visible rows");
    }
    const content = div().flex_none();
    content.extent = extent;
    for (let i = first; i < end; i++) {
      const child = revision === undefined ? row(i) :
        reuse("row:" + handle.id + ":" + i, revision, () => row(i));
      const cell = div().id("row-" + i).absolute().w("100%").h(top(i + 1) - top(i)).overflow_hidden().child(child);
      cell.rowTop = top(i);
      content.child(cell);
    }
    return [content];
  };
  return root;
}
