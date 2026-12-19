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

export function list(div, handle, count, rowHeight, height, row) {
  if (!(handle instanceof ScrollHandle) || !Number.isInteger(count) || count < 0 || count > 100000 ||
      !Number.isFinite(rowHeight) || rowHeight < 1 || rowHeight > 10000 || count * rowHeight > 8000000 ||
      !Number.isFinite(height) || height <= 0 || height > 10000 || Math.ceil(height / rowHeight) > 255 ||
      typeof row !== "function") throw new RangeError("Invalid list dimensions or renderer");
  const root = div().track_scroll(handle).h(height).flex_none().overflow_hidden();
  root.column = true;
  root.rows = () => {
    if (handle.target?.item !== undefined) handle.scrollTo(0, Math.min(count, handle.target.item) * rowHeight);
    const y = Math.min(handle.target?.y ?? handle.metrics().y, Math.max(0, count * rowHeight - height));
    const first = Math.floor(y / rowHeight);
    const end = Math.min(count, Math.ceil((y + height) / rowHeight));
    const content = div().flex_none();
    content.extent = count * rowHeight;
    for (let i = first; i < end; i++) {
      const cell = div().id("row-" + i).absolute().w("100%").h(rowHeight).overflow_hidden().child(row(i));
      cell.rowTop = i * rowHeight;
      content.child(cell);
    }
    return [content];
  };
  return root;
}
