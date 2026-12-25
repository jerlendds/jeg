import { div, v_flex } from "gpui-kit";
import { mobile, theme } from "jeg";

export default class Tasks {
  constructor() {
    this.tasks = JSON.parse(mobile.read("tasks.json") || '["Try a mobile screen","Open the local terminal"]');
  }

  render(cx) {
    const body = v_flex().p(18).gap(12).text_color(theme().foreground);
    body.child("Tasks · " + this.tasks.length);
    this.tasks.forEach((task, index) => {
      body.child(div().p(10).bg(theme().surface).child("✓  " + task).on_click(() => {
        this.tasks.splice(index, 1);
        mobile.write("tasks.json", JSON.stringify(this.tasks));
        cx.notify();
      }));
    });
    if (mobile.panes) body.child("Open desktop panes · " + mobile.panes.length);
    return body;
  }
}
