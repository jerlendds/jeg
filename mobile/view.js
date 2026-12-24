import { View, v_flex } from "gpui-kit";
import { theme } from "jeg";

export default class Workspace extends View {
  render(cx) {
    const colors = theme();
    return v_flex().p(20).gap(12)
      .bg(colors.surface).text_color(colors.foreground)
      .child("My workspace");
  }
}
