import { JSX } from "preact"

/**
 * Feature illustrations for the home frame. Each one is the product's own material
 * (its commands, settings, patch files), drawn as interface rather than as a picture.
 * Patch names and line counts mirror the repository's `patches/` stack.
 */

/** Pixel glyphs: one to five squares, the bullet language of the comparison lists. */
export function PixelGlyph({ n }: { n: number }) {
  const layouts: [number, number][][] = [
    [[4, 4]],
    [
      [1, 4],
      [7, 4],
    ],
    [
      [4, 1],
      [1, 7],
      [7, 7],
    ],
    [
      [1, 1],
      [7, 1],
      [1, 7],
      [7, 7],
    ],
    [
      [4, 0],
      [0, 3],
      [8, 3],
      [2, 8],
      [6, 8],
    ],
  ]
  const cells = layouts[Math.min(Math.max(n, 1), 5) - 1]
  return (
    <svg class="pixel-glyph" viewBox="0 0 11 11" aria-hidden="true">
      {cells.map(([x, y]) => (
        <rect x={x} y={y} width="3" height="3" />
      ))}
    </svg>
  )
}

function ModVisual() {
  return (
    <div class="vis vis-mod" aria-hidden="true">
      <div class="vis-window">
        <div class="vis-window-bar">
          <span class="vis-dots">
            <i />
            <i />
            <i />
          </span>
          <span class="vis-window-title">UI Mods · Project Health</span>
        </div>
        <div class="vis-mod-body">
          <div class="vis-stat">
            <span class="vis-stat-label">Errors</span>
            <span class="vis-stat-value is-red">3</span>
          </div>
          <div class="vis-stat">
            <span class="vis-stat-label">Warnings</span>
            <span class="vis-stat-value is-amber">12</span>
          </div>
          <div class="vis-mod-actions">
            <span class="vis-chip is-dark">Open Diagnostics</span>
            <span class="vis-chip">Open in Split</span>
          </div>
        </div>
      </div>
      <pre class="vis-code">
        <span class="k">return</span> v_flex().gap(<span class="n">8</span>).child(
        {"\n"}
        {"  "}
        <span class="s">
          `Errors: ${"{"}summary.errors{"}"}`
        </span>
        ){"\n"}
      </pre>
      <span class="vis-sample">sample values</span>
    </div>
  )
}

function PrivacyVisual() {
  const rows: [string, string, boolean][] = [
    ["Usage metrics", "Off", false],
    ["Diagnostic uploads", "Off", false],
    ["Update feed", "Jeg Releases", true],
  ]
  return (
    <div class="vis vis-privacy" aria-hidden="true">
      <div class="vis-settings">
        {rows.map(([label, value, on]) => (
          <div class="vis-setting">
            <span>{label}</span>
            <span class="vis-setting-value">
              {value}
              <span class={`vis-switch ${on ? "is-on" : ""}`}>
                <i />
              </span>
            </span>
          </div>
        ))}
      </div>
      <span class="vis-caption">Switched off when Jeg is compiled, not in a settings file.</span>
    </div>
  )
}

const PATCHES: [string, number, number][] = [
  ["010-branding", 20, 27],
  ["020-disable-telemetry", 13, 7],
  ["030-jeg-updates", 43, 35],
  ["040-native-ui-mods", 78, 3],
]

function PatchVisual() {
  const max = 80
  return (
    <div class="vis vis-patches" aria-hidden="true">
      <div class="vis-base">
        <span>zed</span>
        <span class="vis-base-tag">v1.33.0 · 3b41dc2</span>
      </div>
      {PATCHES.map(([name, add, del]) => (
        <div class="vis-patch">
          <span class="vis-patch-name">{name}.patch</span>
          <span class="vis-patch-bars">
            <span class="vis-del" style={{ width: `${(del / max) * 100}%` }} />
            <span class="vis-add" style={{ width: `${(add / max) * 100}%` }} />
          </span>
          <span class="vis-patch-count">
            <b>+{add}</b> −{del}
          </span>
        </div>
      ))}
    </div>
  )
}

function RemoteVisual() {
  return (
    <div class="vis vis-remote" aria-hidden="true">
      <svg class="vis-remote-lines" viewBox="0 0 400 220" preserveAspectRatio="none">
        <path d="M200 110 L70 50" />
        <path d="M200 110 L330 50" />
        <path d="M200 110 L200 190" class="is-dashed" />
      </svg>
      <span class="vis-node is-hub">jegd</span>
      <span class="vis-node is-a">
        laptop <em>LAN</em>
      </span>
      <span class="vis-node is-b">
        build-box <em>Tailscale</em>
      </span>
      <span class="vis-node is-c">
        Secure Sync <em>$5/mo</em>
      </span>
      <span class="vis-badge">Planned</span>
    </div>
  )
}

const VISUALS: Record<string, () => JSX.Element> = {
  mods: ModVisual,
  privacy: PrivacyVisual,
  patches: PatchVisual,
  remote: RemoteVisual,
}

export function FeatureVisual({ name }: { name: string }) {
  const Visual = VISUALS[name]
  return Visual ? <Visual /> : <div class="vis" aria-hidden="true" />
}
