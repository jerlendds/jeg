import { View, div, h_flex, v_flex, input, ScrollHandle } from "gpui-kit";
import { run, snapshot, agents, panes, knownAgents, diagnostics, localStorage } from "jeg";

const session = (action, fields = {}) => run("session.change", { action, ...fields });
const open = (region, fields = {}) => run("modal.open", { props: { region, ...fields } });
const row = () => h_flex().gap(4);
const column = () => v_flex().gap(5);
function button(id, title, click, selected = false) {
  const b = div()
    .id(id)
    .px(7)
    .py(4)
    .rounded(5)
    .truncate()
    .tooltip(title)
    .hover_bg("#719be538")
    .focus_bg("#719be566")
    .on_click(click)
    .child(title);
  return selected ? b.bg("#719be542").font_weight(600) : b;
}

export default class Chrome extends View {
  init(props, cx) {
    this.props = props ?? {};
    this.region = this.props.region ?? "welcome";
    if (this.region === "launch") run("programs.check");
    this.agentScroll = new ScrollHandle("agents");
    this.scroll = new ScrollHandle("content");
    this.folded = new Set();
    if (this.region === "rename") {
      this.field = input(this.props.title);
      this.field.focus(cx);
    }
  }

  toggle(key, cx) {
    if (!this.folded.delete(key)) this.folded.add(key);
    cx.notify();
  }

  onKey({ key }) {
    if (key === "escape" && this.region === "header") run("pane.focus", { pane: this.props.pane });
    if (key === "n" && ["tabs", "sheet-tabs"].includes(this.region)) open("launch");
    if (key === "s" && this.region === "spaces") open("picker");
  }

  watchWidth(list) {
    list.on("size", ({ width }, cx) => {
      const rail = width > 0 && width < 110;
      if (rail !== this.rail) {
        this.rail = rail;
        cx.notify();
      }
    });
  }

  render() {
    if (this.region === "side")
      return column().child(this.content("spaces").flex_1()).child(this.content("agents").flex_1());
    return this.content(this.region);
  }

  content(region) {
    const data = snapshot("features")?.sessions;
    const spaces = (data?.spaces ?? []).filter(
      (s) => !s.temporary && !s.machineTemporary && !(data.temporary && s.machine === data.machine),
    );
    const current = spaces.find((s) => s.id === data.active);
    const { props } = this;
    const list = column().p(7).track_scroll(region === "agents" ? this.agentScroll : this.scroll);
    const close = () => run("view.close");
    const finish = (action) => () => {
      action();
      close();
    };
    const select = (id) => session("select", { id });
    const rename = (item) => open("rename", { id: item.id, title: item.title });
    const fold = (id, title) =>
      button(id, (this.folded.has(id) ? "› " : "⌄ ") + title, (_, cx) => this.toggle(id, cx));

    if (region === "spaces" || region === "picker") {
      const rail = region === "spaces" && this.rail;
      if (region === "spaces") this.watchWidth(list);
      if (region === "spaces") {
        list.child(
          button("rail", rail ? "»" : "«   Spaces", (_, cx) => {
            this.rail = !rail;
            run("layout.resize", { id: props.sidebar ?? "sidebar", px: rail ? 220 : 70 });
            cx.notify();
          }),
        );
      } else list.child("Choose a space");
      const machines = new Map();
      for (const space of spaces) {
        if (!machines.has(space.machine)) machines.set(space.machine, []);
        machines.get(space.machine).push(space);
      }
      const saved = localStorage.getItem("machine-order");
      const order = saved ? JSON.parse(saved) : [];
      const keys = [...new Set([...order.filter((k) => machines.has(k)), ...machines.keys()])];
      for (const machine of keys) {
        const group = machines.get(machine);
        const key = "machine-" + machine;
        if (!rail) {
          const heading = row().child(fold(key, machine + " · " + group.length).flex_1());
          if (region === "spaces" && machine !== keys[0])
            heading.child(
              button("first-" + machine, "↑", (_, cx) => {
                localStorage.setItem(
                  "machine-order",
                  JSON.stringify([machine, ...keys.filter((k) => k !== machine)]),
                );
                cx.notify();
              }),
            );
          list.child(heading);
        }
        if (!rail && this.folded.has(key)) continue;
        group.forEach((space, i) => {
          const { id, title } = space;
          const activate = () => select(id);
          const line = row().child(
            button(
              "space-" + id,
              rail ? title.slice(0, 2) : title,
              region === "picker" ? finish(activate) : activate,
              id === current?.id,
            ).flex_1(),
          );
          if (!rail && region === "spaces") {
            if (i) line.child(button("up-" + id, "↑", () => session("move", { id, index: i - 1 })));
            line.child(button("edit-" + id, "…", () => rename(space)));
          }
          list.child(line);
        });
      }
      if (data)
        list.child(button("create", rail ? "+" : "+ Register workspace", () => session("newSpace")));
      else list.child("Local sessions unavailable");
      if (region === "picker") list.child(button("cancel", "Cancel", close));
      return list;
    }

    if (region === "agents") {
      const all = [...agents()];
      const priority = new Map((this.agentOrder ?? []).map((id, i) => [id, i]));
      all.sort(
        (a, b) => (priority.get(a.address) ?? all.length) - (priority.get(b.address) ?? all.length),
      );
      this.watchWidth(list);
      if (this.rail) {
        for (const { address, label, app, program, focused } of all)
          list.child(
            button(
              "agent-" + address,
              (label || program?.name || app).slice(0, 2),
              () => run("agent.focus", { address }),
              focused,
            ),
          );
        return list;
      }
      list.child("Agents · " + all.length);
      const groups = new Map();
      const order = all.map((a) => a.address);
      for (const agent of all) {
        const group = agent.pinned
          ? "Pinned"
          : agent.child || agent.parent
            ? "Helpers"
            : agent.status === "idle"
              ? "Idle"
              : "Active";
        if (!groups.has(group)) groups.set(group, []);
        groups.get(group).push(agent);
      }
      for (const name of ["Pinned", "Active", "Helpers", "Idle"]) {
        const rows = groups.get(name);
        if (!rows) continue;
        list.child(fold(name, name + " · " + rows.length));
        if (this.folded.has(name)) continue;
        for (const { address, app, program, label, status, pinned, focused, kind, child, parent } of rows) {
          const line = row().child(
            button(
              "agent-" + address,
              (label || program?.name || app) + " · " + status,
              () => run("agent.focus", { address }),
              focused,
            ).flex_1(),
          );
          const index = order.indexOf(address);
          if (index > 0)
            line.child(
              button("up-" + address, "↑", (_, cx) => {
                const addresses = [...order];
                addresses.splice(index, 1);
                addresses.unshift(address);
                this.agentOrder = addresses;
                run("agent.order", { addresses });
                cx.notify();
              }),
            );
          if (child || parent)
            line.child(button("peek-" + address, "Peek", () => run("agent.peek", { address })));
          if (kind === "terminal")
            line.child(
              button("pin-" + address, pinned ? "★" : "☆", () =>
                run("agent.pin", { address, pinned: !pinned }),
              ),
            );
          list.child(line);
        }
      }
      return list;
    }

    if (region === "workspace")
      return row()
        .child(button("sidebar", "Sidebar", () => run("layout.toggle", { id: props.sidebar ?? "sidebar" })))
        .child(button("picker", "Spaces", () => open("picker")))
        .child(button("help", "Help", () => open("welcome")));

    const panels = (bar) => {
      if (current)
        for (const action of ["files", "changes"])
          bar.child(button(action, action === "files" ? "Files" : "Changes",
            () => session(action, { id: current.id }), data.panels?.[action]));
      return bar;
    };
    if (region === "tabs" || region === "sheet-tabs") {
      const bar = row()
        .p(4)
        .track_scroll(this.scroll)
        .child(button("picker", "Spaces", () => open("picker")));
      const recent = data?.recentTabs?.find(
        (id) => id !== data.tab && current?.tabs.some((t) => t.id === id),
      );
      if (recent) bar.child(button("recent-tab", "↶", () => select(recent)));
      for (const tab of current?.tabs ?? []) {
        const active = tab.id === data.tab;
        bar
          .child(button("tab-" + tab.id, tab.title, () => select(tab.id), active))
          .child(button("edit-" + tab.id, "…", () => rename(tab)));
      }
      if (region === "sheet-tabs") panels(bar);
      return bar.child(button("launch", "＋ New", () => open("launch")));
    }

    if (region === "header" || region === "menu") {
      const pane = props.pane;
      const target = (panes() ?? []).find((p) => p.pane === pane);
      if (!target) return div().child("Pane unavailable");
      const title = target.name || target.title || target.folder || "Editor";
      if (region === "header")
        return row()
          .px(5)
          .child(button("focus", target.branch ? title + " · " + target.branch : title, () => run("pane.focus", { pane }), target.focused).flex_1())
          .child(button("menu", "•••", () => open("menu", { pane, terminal: target.terminal })));
      list.child(title);
      if (props.terminal && target.terminal === props.terminal)
        list.child(
          button(
            "terminal",
            "Terminal menu",
            finish(() => run("terminal.menu", { terminal: props.terminal })),
          ),
        );
      list
        .child(
          button(
            "zoom",
            target.zoomed ? "Restore" : "Zoom",
            finish(() => run("pane.zoom", { pane })),
          ),
        )
        .child(
          button(
            "split",
            "Split with terminal",
            finish(() => run("pane.split", { pane, direction: "right" })),
          ),
        )
        .child(button("rename", "Rename pane", () => open("rename", { pane, title })))
        .child(button("close", "Close pane…", () => open("confirm", { pane })));
    } else if (region === "toast") {
      list.child(props.message ?? props.title ?? "");
    } else if (region === "peek") {
      const agent = agents().find((a) => a.address === props.address);
      if (agent) list.child(button("peek", agent.label || agent.program?.name || agent.app,
        finish(() => run("agent.peek", { address: agent.address }))));
      else list.child("Agent unavailable");
    } else if (region === "confirm") {
      list.child("Close this pane?").child(
        button(
          "yes",
          "Close pane",
          finish(() => run("pane.close", { pane: props.pane })),
        ),
      );
    } else if (region === "rename") {
      list
        .child("Rename")
        .child(this.field.render())
        .child(
          button(
            "save",
            "Save",
            finish(() => {
              const name = this.field.value;
              if (props.pane) run("pane.rename", { pane: props.pane, name });
              else session("rename", { id: props.id, name });
            }),
          ),
        );
    } else if (region === "launch") {
      list.child("New session");
      if (current)
        list.child(
          button(
            "new",
            "New session tab",
            finish(() => session("newTab")),
          ),
        );
      else if (data)
        list.child(
          button(
            "register",
            "Register workspace",
            finish(() => session("newSpace")),
          ),
        );
      for (const p of panes() ?? []) {
        const pane = p.pane;
        list.child(
          button(
            "shell-" + pane,
            "Terminal beside " + (p.name || p.title || pane),
            finish(() => run("pane.split", { pane, direction: "right" })),
          ),
        );
        for (const a of knownAgents().filter((a) => a.run.length && a.installed !== false))
          list.child(
            button(
              a.id + "-" + pane,
              "↳ " + a.program.name,
              finish(() => run("pane.split", { pane, launcher: a.id })),
            ),
          );
      }
    } else if (region === "status") {
      const { errors, warnings } = diagnostics.summary();
      const all = agents();
      const bar = row()
        .px(5)
        .child(
          button("sidebar", "Sidebar", () => run("layout.toggle", { id: props.sidebar ?? "sidebar" })),
        );
      panels(bar);
      const previous = spaces.find((s) => s.id === data?.recent?.[1]);
      if (previous) bar.child(button("recent", "↶ " + previous.title, () => select(previous.id)));
      return bar
        .child(
          div()
            .flex_1()
            .truncate()
            .child(
              all.filter((a) => a.status === "blocked").length +
                " waiting · " +
                all.filter((a) => a.status === "working").length +
                " working · " +
                errors +
                " errors · " +
                warnings +
                " warnings",
            ),
        )
        .child(button("help", "Help", () => open("welcome")));
    } else {
      list
        .child("Welcome to Jeg")
        .child(
          "Register a local workspace in Spaces, then use New to save a session tab or start a terminal.",
        )
        .child("Tab moves between actions. Enter activates one. Escape dismisses this view.")
        .child(
          button(
            "docs",
            "Editor guide",
            finish(() => run("app.help")),
          ),
        )
        .child(
          button(
            "native",
            "Return to native workspace",
            finish(() => run("layout.switch", { name: "native" })),
          ),
        );
    }
    return list.child(button("cancel", "Dismiss", close));
  }
}
