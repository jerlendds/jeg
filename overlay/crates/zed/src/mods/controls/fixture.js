import { v_flex, editor, button, markdown, code, input, textarea, toggle, checkbox } from "gpui-kit";

export default class Fixture {
  init(props) {
    this.field = editor(props.text, {
      onChange: value => { this.result = value; },
      onSelectionChange: range => { this.result += ":" + range.start + "-" + range.end; },
    });
    this.preview = markdown("**é🦀**", { highlights: [{ start: 2, end: 5 }] });
    this.viewer = code(props.text);
    this.line = input();
    this.notes = textarea();
  }
  onKey(event, cx) {
    if (event.key === "show" && this.field.selection) throw new Error("Stale selection");
    this.hidden = event.key === "hide";
    if (event.key === "focus") this.field.focus(cx);
    cx.notify();
  }
  render() {
    if (this.hidden) return "hidden";
    if (this.done) return this.result;
    return v_flex()
      .child(this.field.render({ wrap: !!this.result }))
      .child(button("close", "Close", (_, cx) => {
        this.field.release(cx);
        this.done = true;
        try { this.field.focus(cx); } catch { this.result += ":closed"; }
      }))
      .child(this.preview.render()).child(this.viewer.render())
      .child(this.line.render()).child(this.notes.render())
      .child(toggle("switch", true, () => {})).child(checkbox("check", false, () => {}));
  }
}
