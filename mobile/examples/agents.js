import { div, v_flex } from "gpui-kit";
import { agents, theme } from "jeg";

export default class Conversations {
  render() {
    const body = v_flex().p(18).gap(12).text_color(theme().foreground);
    body.child("Codex conversations");
    if (!agents.list().length) body.child("Open with Share… → Codex conversations.");
    for (const thread of agents.list()) {
      body.child(div().p(12).bg(theme().surface)
        .child(thread.title + " · " + thread.status + " · Request summary")
        .on_click(() => agents.send(thread.id, "Summarize progress and remaining work.")));
    }
    return body;
  }
}
