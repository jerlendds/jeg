import { JSX } from "preact"
import { repoFacts } from "./repo"

/**
 * Illustrations for the home frame, drawn as working HTML from the product's own material:
 * its commands, settings, mod files and patch stack. None is a screenshot, and the page
 * says so. All are aria-hidden; the text beside them carries the meaning.
 */

const TOKEN =
  /(\/\/.*$|#.*$)|("(?:[^"\\]|\\.)*"|`[^`]*`)|\b(import|from|export|default|class|extends|return|const|if)\b|\b(\d+)\b/gm

/** Just enough highlighting for the short snippets below. */
function Code({ text }: { text: string }) {
  const out: (string | JSX.Element)[] = []
  let last = 0
  for (const m of text.matchAll(TOKEN)) {
    out.push(text.slice(last, m.index))
    const kind = m[1] ? "c" : m[2] ? "s" : m[3] ? "k" : "n"
    out.push(<span class={kind}>{m[0]}</span>)
    last = m.index + m[0].length
  }
  out.push(text.slice(last))
  return <div class="code">{out}</div>
}

const COUNTER = `import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";

export default class Counter extends View {
  init(props) {
    this.count = props?.start ?? 0;
  }
}`

const MANIFEST = `{
  "name": "Counter",
  "description": "An independent count in each view.",
  "commands": [
    { "title": "Counter: Open Tab",
      "surface": "tab" }
  ]
}`

const KEYMAP = `[{
  "bindings": {
    "ctrl-alt-m": [
      "ui_mods::RunCommand",
      { "command": "window.maximize" }
    ]
  }
}]`

const CLI = `# read or invoke commands
jeg --host-command commands.list
jeg --host-command host.snapshot \\
  --host-args '{"topic":"window"}'`

const TREE = `mods/
├── counter/
│   ├── mod.json
│   └── main.js
└── project-health/
    ├── mod.json
    └── main.js`

function Health() {
  return (
    <div class="health">
      <div>
        <span>Errors</span>
        <b class="is-red">3</b>
      </div>
      <div>
        <span>Warnings</span>
        <b class="is-amber">12</b>
      </div>
      <p>
        <span class="chip is-on">Open Diagnostics</span>
        <span class="chip">Open in Split</span>
      </p>
    </div>
  )
}

function Settings() {
  const rows: [string, string, boolean][] = [
    ["Usage metrics", "Off", false],
    ["Diagnostic uploads", "Off", false],
    ["Update feed", "Jeg Releases", true],
  ]
  return (
    <div class="settings">
      {rows.map(([label, value, on]) => (
        <div>
          <span>{label}</span>
          <span class="value">
            {value}
            <i class={on ? "switch is-on" : "switch"} />
          </span>
        </div>
      ))}
    </div>
  )
}

function Patches({ limit }: { limit: number }) {
  const { tag, commit, patches } = repoFacts()
  const shown = patches.slice(0, limit)
  const max = Math.max(1, ...shown.map((p) => p.added + p.removed))
  const more = patches.length - shown.length
  return (
    <div class="patches">
      {tag && (
        <div class="base">
          <span>zed {tag}</span>
          <span>{commit}</span>
        </div>
      )}
      {shown.map((p) => (
        <div>
          <span class="name">{p.name}</span>
          <span class="bars">
            <i class="add" style={{ width: `${(p.added / max) * 100}%` }} />
            <i class="del" style={{ width: `${(p.removed / max) * 100}%` }} />
          </span>
          <span class="count">
            +{p.added} −{p.removed}
          </span>
        </div>
      ))}
      {more > 0 && <div class="more">and {more} more, in filename order</div>}
    </div>
  )
}

function Window({
  title,
  tone = "",
  children,
}: {
  title: string
  tone?: string
  children: JSX.Element
}) {
  return (
    <div class={`win ${tone}`}>
      <div class="win-bar">{title}</div>
      {children}
    </div>
  )
}

/** The hero: one editor, many looks. Each window carries real material in its own palette. */
export function HeroWall() {
  return (
    <div class="wall" aria-hidden="true">
      <div class="wall-plane">
        <div>
          <Window title="keymap.json" tone="t-amber">
            <Code text={KEYMAP} />
          </Window>
          <Window title="main.js — counter">
            <Code text={COUNTER} />
          </Window>
          <Window title="Settings" tone="t-paper">
            <Settings />
          </Window>
          <Window title="mod.json" tone="t-blue">
            <Code text={MANIFEST} />
          </Window>
        </div>
        <div>
          <Window title="mod.json — counter" tone="t-blue">
            <Code text={MANIFEST} />
          </Window>
          <Window title="UI Mods · Project Health" tone="t-paper">
            <Health />
          </Window>
          <Window title="patches/">
            <Patches limit={6} />
          </Window>
          <Window title="terminal" tone="t-amber">
            <Code text={CLI} />
          </Window>
        </div>
        <div>
          <Window title="terminal" tone="t-oxide">
            <Code text={CLI} />
          </Window>
          <Window title="mods" tone="t-white">
            <Code text={TREE} />
          </Window>
          <Window title="main.js — counter" tone="t-violet">
            <Code text={COUNTER} />
          </Window>
          <Window title="UI Mods · Project Health">
            <Health />
          </Window>
        </div>
      </div>
    </div>
  )
}

function ModVisual() {
  return (
    <div class="vis vis-mods">
      <Window title="UI Mods · Project Health">
        <Health />
      </Window>
      <Window title="main.js">
        <Code text={"return v_flex()\n  .gap(8)\n  .child(`Errors: ${summary.errors}`);"} />
      </Window>
      <small>Sample values</small>
    </div>
  )
}

function RemoteVisual() {
  return (
    <div class="vis vis-remote">
      <svg viewBox="0 0 400 200" preserveAspectRatio="none">
        <path d="M200 100 L72 46 M200 100 L328 46" />
        <path d="M200 100 L200 170" class="is-dashed" />
      </svg>
      <span class="node is-hub">jegd</span>
      <span class="node is-a">
        laptop <em>LAN</em>
      </span>
      <span class="node is-b">
        build-box <em>Tailscale</em>
      </span>
      <span class="node is-c">
        Secure Sync <em>optional</em>
      </span>
    </div>
  )
}

const VISUALS: Record<string, () => JSX.Element> = {
  mods: ModVisual,
  privacy: () => (
    <div class="vis">
      <Settings />
    </div>
  ),
  patches: () => (
    <div class="vis">
      <Patches limit={8} />
    </div>
  ),
  remote: RemoteVisual,
}

export function FeatureVisual({ name }: { name: string }) {
  const Visual = VISUALS[name]
  return Visual ? (
    <div aria-hidden="true">
      <Visual />
    </div>
  ) : null
}
