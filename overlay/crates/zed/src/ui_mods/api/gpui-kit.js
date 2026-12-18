export class View {}

class Element {
  constructor(column = false) {
    this.column = column;
    this.children = [];
  }

  id(id) { this.key = id; return this; }
  gap(pixels) { this.spacing = pixels; return this; }
  p(pixels) { this.padding = pixels; return this; }
  cursor_pointer() { this.pointer = true; return this; }
  child(value) { this.children.push(value); return this; }
  on_click(handler) { this.click = handler; return this; }
  onDrag(handler) { this.drag = handler; return this; }
}

export function div() { return new Element(); }
export function v_flex() { return new Element(true); }
