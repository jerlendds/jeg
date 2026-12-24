import { View, div, h_flex, v_flex } from "gpui-kit";
import { file } from "jeg";
import { rows } from "./rows.js";

export default class Table extends View {
  async init() {
    this.row = this.column = 0;
    const current = file.current();
    if (!current) return;
    this.data = rows(await file.read(), current.extension.toLowerCase() === "tsv" ? "\t" : ",");
    this.width = this.data.reduce((width, row) => Math.max(width, row.length), 0);
  }

  render() {
    if (!this.data) return div().p(12).child("Open a CSV or TSV file to view a table.");
    if (!this.data.length) return div().p(12).child("Empty file");
    const controls = h_flex().gap(10).items_center();
    const page = (axis, delta, limit, label) => {
      const next = this[axis] + delta;
      if (next < 0 || next >= limit) return;
      controls.child(div().id(label).cursor_pointer().px(6).py(4).rounded(4)
        .hover_bg("#63789444").child(label).on_click((_, cx) => {
          this[axis] = next;
          cx.notify();
        }));
    };
    const range = (start, size, count) => `${start + 1}–${Math.min(start + size, count)} of ${count}`;
    controls.child(`Rows ${range(this.row, 10, this.data.length)} · Columns ${range(this.column, 4, this.width)}`);
    page("row", -10, this.data.length, "Up");
    page("row", 10, this.data.length, "Down");
    page("column", -4, this.width, "Left");
    page("column", 4, this.width, "Right");
    return v_flex().p(12).gap(4).child(controls).children(
      this.data.slice(this.row, this.row + 10).map((row, index) =>
        h_flex().bg(index % 2 ? "#63789418" : "#63789430").children(
          row.slice(this.column, this.column + 4).map(cell =>
            div().flex_1().overflow_hidden().px(8).py(5).child(cell.split("\r").join(" ").split("\n").join(" "))
          )
        )
      )
    );
  }
}
