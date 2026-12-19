import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { diagnostics, run } from "jeg";

export default class ProjectHealth extends View {
  init(props) {
    this.inSplit = props?.inSplit === true;
  }

  onDrag(_event, _cx) {
    return true;
  }

  render() {
    const { errors, warnings } = diagnostics.summary();
    const panel = v_flex()
      .p(12)
      .gap(8)
      .child("Project Health")
      .child(`${errors} ${errors === 1 ? "error" : "errors"} · ${warnings} ${warnings === 1 ? "warning" : "warnings"}`)
      .child(div().id("diagnostics").on_click(() => run("diagnostics.open")).child("Open Diagnostics"));

    if (!this.inSplit) {
      panel.child(div().id("split").on_click(() => run("pane.split", {
        direction: "right",
        mod: "project-health",
        props: { inSplit: true },
      })).child("Open in Split"));
    }
    return panel;
  }
}
