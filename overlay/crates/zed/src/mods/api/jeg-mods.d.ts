declare module "gpui-kit" {
  export interface FocusHandle { focus(): void }
  /** Valid only during the synchronous part of the callback that received it. */
  export interface ViewContext {
    focus_handle(): FocusHandle;
    readonly visible: boolean;
    /** True during `jeg mod check` and reload probes. Jobs and host effects will never dispatch. */
    readonly checking: boolean;
    /** Milliseconds since the Unix epoch. There is no Date in a mod. */
    readonly now: number;
    /** In render, invalidate this view when the topic changes. */
    subscribe(topic: import("jeg").SnapshotTopic | "visibility" | "local_storage" | "shared"): void;
    notify(): void;
    /** Start after this callback. Returns a cancellable ID, or zero during checks. */
    spawn(callback: (task: SpawnContext) => void | Promise<void>): number;
    task(callback: JobCallback): number;
    /** One-shot timer; delays are whole milliseconds, clamped to at least 16 ms. */
    after(delayMs: number, callback: JobCallback): number;
    effect(name: string, callback: (cx: ViewContext, result: EffectResult) => void | Promise<void>): number;
    cancel(jobId: number): boolean;
  }

  export interface SpawnContext {
    readonly cancelled: boolean;
    notify(): void;
    sleep(delayMs: number): Promise<void>;
    nextCommand(): Promise<NonNullable<ReturnType<typeof import("jeg").nextCommand>>>;
  }

  export type EffectResult =
    | { kind: "process"; exitCode: number | null; stdout: string }
    | { kind: "get"; status: number; body: string }
    | { error: "denied" | "busy" | "start" | "unreachable" | "timeout" | "limit" };

  export type JobCallback = (cx: ViewContext) => void | Promise<void>;

  /** Closing views cannot issue commands or schedule normal jobs. */
  export interface CloseContext {
    /** Call before the first await; delay must be 0–80 ms. */
    sleep(delayMs: number): Promise<void>;
  }

  export interface ClickEvent {
    readonly type: "click";
  }

  export interface DragEvent {
    readonly type: "drag";
    /** Pointer position in window coordinates, in logical pixels. */
    readonly x: number;
    readonly y: number;
    /** Movement in logical pixels from where the drag began. */
    readonly deltaX: number;
    readonly deltaY: number;
  }

  export interface KeyEvent {
    readonly type: "key";
    /** The unmodified key name, such as "r", "1", "escape" or "left". */
    readonly key: string;
  }

  /** Logical pixels, or a share of the parent such as "50%". */
  export type Size = number | string;
  /** "#rrggbb" or "#rrggbbaa". */
  export type Color = string;

  export type MotionProperty = "opacity" | "w" | "h" | "left" | "right" | "top" | "bottom";

  export interface ScrollMetrics {
    readonly x: number;
    readonly y: number;
    readonly maxX: number;
    readonly maxY: number;
    readonly width: number;
    readonly height: number;
  }
  export class ScrollHandle {
    constructor(id: string);
    static new(): ScrollHandle;
    scroll_to_item(index: number): void;
    scroll_to(x: number, y: number): void;
    offset(): Position;
    viewport_size(): { width: number; height: number };
    content_size(): { width: number; height: number };
    metrics(): ScrollMetrics;
    scrollTo(x: number, y: number): void;
    scrollToItem(index: number): void;
  }
  /** Reuse an unchanged subtree by key and Object.is version across adjacent renders. */
  export function memo<T extends Element | string | number>(key: string, version: unknown, build: () => T): T;
  export interface ListOptions {
    axis?: "x" | "y";
    overscan?: number;
    key?: (index: number) => string;
    itemRevision?: (index: number) => unknown;
  }
  export function uniform_list(handle: ScrollHandle, count: number, rowHeight: number,
    height: number, row: (index: number) => Element | string | number, revision?: unknown, options?: ListOptions): Element;
  export class RowHeights {
    constructor(heights: readonly number[]);
    readonly length: number;
    offset(index: number): number | undefined;
  }
  export function virtual_list(handle: ScrollHandle, heights: RowHeights,
    height: number, row: (index: number) => Element | string | number, revision?: unknown, options?: ListOptions): Element;
  export function virtual_list(handle: ScrollHandle, count: number, rowHeight: number,
    height: number, row: (index: number) => Element | string | number, revision?: unknown, options?: ListOptions): Element;
  /** Load a mod-local raster image or SVG at intrinsic size. Requires files.read. */
  export function image(path: string): Promise<Element>;
  export const svg: typeof image;
  export function asset(width: number, height: number, pixels: readonly Color[]): Element;
  type Position = { x: number; y: number };
  type PointerPosition = Position & { localX: number; localY: number; width: number; height: number };
  export type MouseButton = "left" | "middle" | "right" | "back" | "forward";
  type Listener<K extends keyof ElementEvents> = (event: Readonly<ElementEvents[K] & { type: K }>, cx: ViewContext) => void;
  export interface ElementEvents {
    mouse_down: PointerPosition;
    mouse_up: PointerPosition;
    mouse_move: PointerPosition;
    window_mouse_move: Position & { local_position: Position; pressed_button: MouseButton | null };
    window_mouse_up: Position & { local_position: Position; button: MouseButton };
    hover: { inside: boolean };
    key_down: { key: string };
    key_up: { key: string };
    drop: Position & { paths?: string[] };
    wheel: Position & {
      deltaX: number;
      deltaY: number;
      control: boolean;
      shift: boolean;
      alt: boolean;
      platform: boolean;
      function: boolean;
    };
    pinch: Position & { delta: number };
    size: { width: number; height: number };
  }
  export type DragEndEvent = Readonly<Position & { type: "drag_end" | "drag_cancel" }>;

  export type CursorStyle =
    | "default" | "pointer" | "text" | "vertical-text"
    | "crosshair" | "grab" | "grabbing" | "not-allowed"
    | "alias" | "copy" | "context-menu" | "w-resize"
    | "e-resize" | "n-resize" | "s-resize" | "ew-resize"
    | "ns-resize" | "nwse-resize" | "nesw-resize" | "col-resize"
    | "row-resize";
  export interface Element {
    children(values: readonly (Element | string | number)[]): this;
    when(condition: unknown, build: (element: this) => this | void): this;
    max_h(size: Size): this;
    active_bg(color: Color): this;
    focus_bg(color: Color): this;
    focusable(): this;
    track_focus(handle: FocusHandle): this;
    stop_propagation(): this;
    drag_paths(paths: readonly string[], options?: { on?: string | null }): this;
    on_mouse_down(button: MouseButton, handler: Listener<"mouse_down">): this;
    on_mouse_up(button: MouseButton, handler: Listener<"mouse_up">): this;
    on_window_mouse_move(handler: Listener<"window_mouse_move">): this;
    on_window_mouse_up(button: MouseButton, handler: Listener<"window_mouse_up">): this;
    on_mouse_move(handler: Listener<"mouse_move">): this;
    on_hover(handler: (inside: boolean, cx: ViewContext) => void): this;
    on_key_down(handler: Listener<"key_down">): this;
    on_key_up(handler: Listener<"key_up">): this;
    on_scroll_wheel(handler: Listener<"wheel">): this;
    on_pinch(handler: Listener<"pinch">): this;
    on_size_change(handler: Listener<"size">): this;
    on_drop(handler: Listener<"drop">): this;
    track_scroll(handle: ScrollHandle): this;
    on<K extends keyof ElementEvents>(type: K,
      handler: (event: Readonly<ElementEvents[K] & { type: K }>, cx: ViewContext) => void): this;
    w(size: Size): this;
    h(size: Size): this;
    min_w(size: Size): this;
    min_h(size: Size): this;
    max_w(size: Size): this;
    /** Grow to share the remaining space equally. */
    flex_1(): this;
    /** Never grow or shrink. */
    flex_none(): this;
    /** Position against the parent, with left, right, top and bottom. */
    absolute(): this;
    left(size: Size): this;
    right(size: Size): this;
    top(size: Size): this;
    bottom(size: Size): this;
    items_start(): this;
    items_center(): this;
    items_end(): this;
    items_baseline(): this;
    justify_start(): this;
    justify_center(): this;
    justify_end(): this;
    justify_between(): this;
    px(pixels: number): this;
    py(pixels: number): this;
    pt(pixels: number): this;
    pr(pixels: number): this;
    pb(pixels: number): this;
    pl(pixels: number): this;
    mt(pixels: number): this;
    ml(pixels: number): this;
    /** Setting bg or hover_bg on a clickable element replaces the button colors. */
    bg(color: Color): this;
    hover_bg(color: Color): this;
    /** Fill with diagonal lines. */
    hatch(color: Color): this;
    border(pixels: number): this;
    border_t(pixels: number): this;
    border_r(pixels: number): this;
    border_b(pixels: number): this;
    border_l(pixels: number): this;
    border_color(color: Color): this;
    rounded(pixels: number): this;
    /** Also colors an icon. Text inside inherits it. */
    text_color(color: Color): this;
    text_size(pixels: number): this;
    line_height(pixels: number): this;
    font_weight(weight: number): this;
    /** Use the buffer font. */
    font_mono(): this;
    /** Shorten text to one line with an ellipsis. Put it directly on the text's parent. */
    truncate(): this;
    whitespace_nowrap(): this;
    overflow_hidden(): this;
    opacity(value: number): this;
    /** Append one frame at a time. The interval is per frame. */
    textFrames(frames: readonly string[], intervalMs: number): this;
    /** Icons only. One revolution every 1–60 whole seconds, default 1. */
    spin(seconds?: number): this;
    /** Travel from start to end and back over one cycle. */
    loop(property: MotionProperty, from: number, to: number, cycleMs: number): this;
    /** Play once when mounted or when the range or duration changes. */
    transition(property: MotionProperty, from: number, to: number, durationMs: number): this;
    /** Needs an id. */
    tooltip(text: string): this;
    id(key: string): this;
    gap(pixels: number): this;
    p(pixels: number): this;
    /** Overrides the default pointer on clickable elements. */
    cursor(style: CursorStyle): this;
    cursor_pointer(): this;
    child(value: Element | string | number): this;
    on_click(handler: (event: ClickEvent, cx: ViewContext) => void | Promise<void>): this;
    onDrag(handler: (event: DragEvent, cx: ViewContext) => boolean | void,
      end?: (event: DragEndEvent, cx: ViewContext) => void): this;
  }

  /**
   * A drawing that stretches to fill its element. Coordinates are in the units
   * passed to canvas(); stroke widths, dashes and radii are in pixels.
   */
  export interface Canvas extends Element {
    /** A linear gradient in degrees, 90 to the right and 180 down. */
    gradient(x: number, y: number, w: number, h: number, angle: number, from: Color, to: Color): this;
    rect(x: number, y: number, w: number, h: number, color: Color, options?: { radius?: number; hatch?: boolean }): this;
    /** Points are [x, y, x, y, …]. */
    line(points: number[], color: Color, options?: { width?: number; dash?: [on: number, off: number] }): this;
    area(points: number[], color: Color): this;
    dot(x: number, y: number, radius: number, color: Color): this;
  }

  /** Live reload creates a fresh instance with the original props. */
  export abstract class View<Props = unknown> {
    init?(props: Props | null, cx: ViewContext): void | Promise<void>;
    close?(cx: CloseContext): void | Promise<void>;
    abstract render(cx: ViewContext): Element | string | number;
    /** Enables title-bar dragging on overlays. Return false to reject a move. */
    onDrag?(event: DragEvent, cx: ViewContext): boolean | void;
    onDragEnd?(event: DragEndEvent, cx: ViewContext): void;
    /** Handles incoming messages instead of queueing them for nextCommand(). */
    onCommand?(message: NonNullable<ReturnType<typeof import("jeg").nextCommand>>, cx: ViewContext): void | Promise<void>;
    /** Unmodified keys pressed while the view has focus, except Tab, Enter and Space. */
    onKey?(event: KeyEvent, cx: ViewContext): void | Promise<void>;
  }

  export function div(): Element;
  /** A row with vertically centered children. */
  export function h_flex(): Element;
  export function v_flex(): Element;
  export function canvas(width: number, height: number): Canvas;
  /** One of the editor's icons, by snake_case name, such as "rotate_cw". */
  export function icon(name: string): Element;
  export function programIcon(program: import("jeg").Program): Element;
}

declare module "gpui-base" {
  export { v_flex, ScrollHandle } from "gpui-kit";
}

declare module "jeg" {
  export type EffectSuccess = Exclude<import("gpui-kit").EffectResult, { error: string }>;
  export function exec(profile: string): Promise<EffectSuccess>;
  export function ja(): Promise<EffectSuccess>;
  export function pickFolder(options?: { prompt?: string }): Promise<string | null>;
  export function pickFiles(options?: { prompt?: string; multiple?: boolean }): Promise<string[] | null>;
  export function readTextFile(path: string, options?: { on?: "local" | "remote" }): Promise<string>;
  export function createTextFile(path: string, text: string): Promise<null>;
  export function writeTextFile(path: string, text: string, expected: string): Promise<null>;
  export function watchFolder(path: string): Promise<string[]> & { cancel(): void };
  export function setWindowTitle(title: string | null): Promise<{ accepted: true }>;
  type NotifyOptions<T> = T extends unknown ? Omit<T, "action"> & {
    action?: "diagnostics.open" | { name: "diagnostics.open"; args?: Record<string, never> };
    timeout?: number;
  } : never;
  export function notify(options: NotifyOptions<HostCommandArgs["notification.show"]>): Promise<{ accepted: true }>;

  export type FolderSnapshot = Record<string, [number, { secs_since_epoch: number; nanos_since_epoch: number } | null, boolean]>;
  export interface OpenedFile {
    name: string;
    extension: string;
    /** Relative to the selected worktree. */
    path: string;
    worktreeId: string;
    remote: false;
    readOnly: true;
  }
  export const file: {
    current(): OpenedFile | null;
    /** The original UTF-8 snapshot. Rejects outside a file handler and for binary files or files over 4 KiB. */
    read(): Promise<string>;
  };

  export const files: {
    read(path: string): Promise<CommandResult<string>>;
    remoteRead(path: string): Promise<CommandResult<string>>;
    asset(path: string): Promise<CommandResult<string>>;
    create(path: string, text: string): Promise<CommandResult<null>>;
    write(path: string, expected: string, text: string): Promise<CommandResult<null>>;
    pick(folder?: boolean): Promise<CommandResult<string | null>>;
    watch(cx: import("gpui-kit").ViewContext, path: string, changed: (result: CommandResult<FolderSnapshot>) => void, remote?: boolean): () => void;
  };
  export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };

  /** A fresh copy of this view's original props, or null if none were supplied. */
  export function props(): Json;
  /** Consume the oldest command queued for this visible copy. */
  export function nextCommand(): { command: string; args: Json } | null;

  export interface LocalStorage {
    readonly length: number;
    key(index: number): string | null;
    getItem(key: string): string | null;
    setItem(key: string, value: string): void;
    removeItem(key: string): void;
    clear(): void;
  }

  export const localStorage: LocalStorage;
  /** Require the explicit state.shared grant. Missing keys read as null. */
  export function shared(key: string): Json;
  export function setShared(key: string, value: Json): void;
  export function removeShared(key: string): void;

  export type WindowBlock = {
    id?: string;
    size?: { px: number } | { weight: number };
    [appearance: string]: unknown;
  } & (
    | { type: "row" | "column"; children: WindowBlock[] }
    | { type: "block"; content: { mod: string; props?: Json } | { terminal: string } }
  );
  export type OverlayOptions = {
    width?: number;
    height?: number;
    frame?: "default" | "none";
    frameless?: boolean;
    at?: [number, number];
    anchor?: [number, number];
  } & (
    | { kind?: "overlay" | "dialog" }
    | ({ kind: "popup" } & ({ anchor: [number, number] } | { at: [number, number] }))
    | ({ kind: "window"; layout?: WindowBlock } & (
        | { key?: undefined; keep?: false; reopen?: false }
        | { key: string; keep?: boolean; reopen?: boolean }
      ))
  );
  export function openOverlay(options?: ViewArgs & OverlayOptions): Promise<string>;
  export function closeOverlay(id?: string | Promise<string>): Promise<void>;

  export interface ViewArgs {
    mod?: string;
    props?: Json;
  }

  /** IDs come from panes(). `paneId` is the older spelling of `pane`; null means omitted. */
  export interface PaneTarget {
    pane?: string | null;
    paneId?: string | null;
  }

  export interface TabArgs extends ViewArgs, PaneTarget {}

  export type Direction = "up" | "down" | "left" | "right";

  /**
   * With `mod` or `props`, another copy of this mod (workspace.open_view).
   * Otherwise a terminal (terminal.open): `argv` is a program and its exact
   * arguments, and without it the usual shell starts.
   */
  export type SplitArgs = PaneTarget & { direction?: Direction } & (
    | { mod?: string; props?: Json; argv?: undefined; launcher?: undefined }
    | { argv?: string[]; launcher?: undefined; mod?: undefined; props?: undefined }
    | { launcher: string; argv?: undefined; mod?: undefined; props?: undefined }
  );

  export type Program = {
    id: string; name: string; icon: string; tint: boolean; tile: string; color: string;
  };
  export type AgentInfo = {
    address: string;
    kind: "terminal" | "native";
    app: string;
    program: Program | null;
    status: "blocked" | "done" | "working" | "idle";
    /** Unix milliseconds of the status change. Acknowledgement preserves it. */
    since: number | null;
    pinned: boolean;
    focused: boolean;
    paneId: string | null;
    parent?: string;
    child?: boolean;
    label?: string | null;
  };
  export function knownAgents(options?: { on?: string }): Programs["knownAgents"];
  export function agents(): AgentInfo[];
  export function setAgentOrder(addresses: string[]): void;

  export type UpdateStatus = {
    mode: "auto" | "notify" | "off";
    installation: "source" | "bundle" | "package" | "external";
    feed: boolean;
    current: string;
    status: "idle" | "checking" | "available" | "downloading" | "installing" | "restart" | "error";
    version: string | null;
    progress: number | null;
    waiting: boolean;
    service: null;
  };

  export type Programs = {
    status: "unknown" | "unavailable" | "checking" | "ready" | "failed";
    knownAgents: { id: string; program: Program; run: string[]; installed: boolean | null }[];
  };

  export interface PaneInfo {
    program: Program | null;
    pane: string;
    /** The ID of the terminal it shows, for `pane.focus`. */
    terminal: string | null;
    /** The ID of the mod it shows. */
    mod: string | null;
    title: string | null;
    /** Set by `pane.rename`. */
    name: string | null;
    folder: string | null;
    branch: string | null;
    /** Null until an agent provider reports one. */
    agent: { app: string; status: string; program: Program | null } | null;
    /** False for every pane while a block of the layout has the keyboard. */
    focused: boolean;
    zoomed: boolean;
    movable: boolean;
    /**
     * Rows of a terminal's history, or null for other items and for full-screen
     * programs. Reads are current, but only a change between the end, the
     * history and a full-screen program redraws a view.
     */
    scroll: { total: number; offset: number; len: number; from_bottom: number } | null;
    /** `#rrggbb` behind a header that set `program_background`, else null. */
    program_background: string | null;
  }

  /** Saved choices or defaults, by option ID: a switch is boolean, a choice is a string. */
  export type ProjectPanelBlock = {
    id: string;
    type: "block";
    optional?: boolean;
    panel_mode?: "normal" | "compact" | "bare";
    content: { panel: "ProjectPanel" | "GitPanel" } | { slot: "space-files" | "space-changes" };
  };
  export type WorktreeControlsBlock = { id: string; type: "block"; content: { slot: "worktrees" } };
  export interface LayoutOptions { [option: string]: boolean | string }

  /** Named colors as `#rrggbb[aa]`. Every theme, light or dark, has the same names. */
  export type ThemeColors = Record<
    | "background" | "canvas" | "chrome" | "surface" | "popover" | "raised"
    | "hover" | "selected" | "selection" | "border" | "input"
    | "foreground" | "muted" | "dim" | "accent" | "accent_foreground"
    | "solid" | "solid_foreground"
    | "working" | "blocked" | "done" | "idle" | "unknown"
    | `ansi${0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15}`,
    string
  >;

  type SessionItem = { id: string; title: string; named: boolean };
  type SessionSpace = SessionItem & { machine: string; tabs: SessionItem[] };
  type LiveItem = SessionItem & { name: string; active: boolean };
  export type SpaceInfo = LiveItem & {
    machine: string | null; tabs: LiveItem[];
    folder: string | null; branch: string | null; status: AgentInfo["status"] | null;
  };
  export type MachineInfo = { id: string | null; name: string | null; layout: "loading" | "ready" | "unavailable" };
  type CellPosition = { row: number; col: number };
  export type TerminalInfo = {
    address: string; view: string | null; cwd: string | null; focused: boolean; block: boolean;
    selection: { start: CellPosition; end: CellPosition } | null;
  };
  /** Unique capture number for a live turn. Zero during preflight. */
  export function revision(): number;
  export function placement(): { key: string | null; position: [number, number] } | null;
  export function spaces(): SpaceInfo[];
  export function machines(): MachineInfo[];
  export function terminals(): TerminalInfo[];
  /** Requires panes.read. Session and agent IDs are null without features.read. */
  export function focused(): {
    space: string | null; tab: string | null; pane: string | null; shown: PaneInfo | null;
    terminal: string | null; cwd: string | null; agent: string | null; selection: TerminalInfo["selection"];
  };
  export function theme(): ThemeColors;
  export function settings(): HostSnapshots["settings"];
  export function keys(): HostSnapshots["keys"];
  export function layouts(): string[];

  export interface HostSnapshots {
    diagnostics: { errors: number; warnings: number };
    project: { remote: boolean; roots: { name: string }[] } | null;
    workspace: { projectId: string; paneCount: number } | null;
    focus: { paneId: string | null; active: boolean } | null;
    panes: PaneInfo[];
    terminals: TerminalInfo[];
    window: { id: string; visible: boolean; maximized: boolean; fullscreen: boolean } | null;
    settings: { dark: boolean; uiFontSize: number; bufferFontSize: number };
    theme: { name: string; appearance: "light" | "dark"; colors: ThemeColors };
    layouts: { names: string[]; paneIds: string[]; activeLayout: string | null; authored: Json; options: LayoutOptions } | null;
    keys: { bindingCount: number; revision: number };
    features: { [provider: string]: Json } & { updates?: UpdateStatus | null;
      sessions?: {
        spaces: SessionSpace[];
        machine?: string | null;
        name?: string | null;
        status?: MachineInfo["layout"];
        active?: string | null;
        tab?: string | null;
        recent?: string[] | null;
        recentTabs?: string[] | null;
      } | null;
      programs?: Programs; agents?: AgentInfo[]; agentStatus?: { status: AgentInfo["status"]; panes: Record<string, AgentInfo["status"]> } };
  }

  export type SnapshotTopic = keyof HostSnapshots;
  /** Reads and subscribes during render. A missing grant throws. */
  export function snapshot<T extends SnapshotTopic>(topic: T): HostSnapshots[T];

  export interface CommandSchema {
    readonly id: string;
    readonly title: string;
    readonly args: Json;
    readonly result: "accepted" | "overlay" | "schemas" | "snapshot" | "layout_catalog";
  }

  export type TerminalPoint = [row: number, column: number];
  export type TerminalColor = [h: number, s: number, l: number, a: number];
  export function terminalRows(terminal: string, from: number, count: number): Promise<TerminalSnapshot["rows"] | null>;
  export interface TerminalSnapshot {
    columns: number;
    rows: { line: number; wrap: boolean; cells: [column: number, width: number, text: string][] }[];
    offset: number;
    history: number;
    alternate: boolean;
    selection: { start: TerminalPoint; end: TerminalPoint; block: boolean } | null;
    focused: boolean;
    cellWidth: number;
    rowHeight: number;
    background: TerminalColor | null;
    bands: [row: number, color: TerminalColor][];
  }
  export interface TerminalStyle {
    font?: string;
    scale?: number;
    padding?: number;
    opacity?: number;
    contrast?: number;
    scroll?: number;
    scrollbar?: boolean;
    rtl?: boolean;
    ligatures?: boolean;
  }
  export interface HostCommandArgs {
    "terminal.rows": { terminal: string; from: number; count: number };
    "terminal.right_click": { terminal?: string; to: "menu" | "program" };
    "terminal.snapshot": { terminal: string };
    "terminal.scroll": { terminal?: string } & ({ lines: number } | { pages: number } | { to: "top" | "bottom" });
    "terminal.select": { terminal?: string; at?: "cursor" | { row: number; col: number }; to?: { row: number; col: number }; mode?: "cell" | "word" | "line" } | undefined | { terminal?: string; anchor: TerminalPoint; head: TerminalPoint; unit?: "cell" | "word" | "line" };
    "terminal.search": { terminal?: string; query?: string; reverse?: boolean } | undefined;
    "terminal.motion": { terminal: string; key: string };
    "terminal.menu": { terminal: string };
    "terminal.style": { terminal: string; style: TerminalStyle };
    "terminal.copy": { terminal?: string } | undefined;
    "terminal.key": { terminal?: string; key: string };
    "terminal.paste": { terminal: string; text: string };
    "commands.list": undefined;
    "layout.list": undefined;
    "layout.switch": { name?: string } | undefined;
    "layout.set": { name?: string; layout: Json };
    "layout.select": { stack: string; child: string };
    "layout.show": { id: string };
    "layout.hide": { id: string };
    "layout.toggle": { id: string };
    "layout.resize": { id: string } & ({ px: number } | { weight: number });
    "layout.clone": { name?: string; as?: string } | undefined;
    "layout.reset": { name?: string } | undefined;
    "host.snapshot": { topic?: SnapshotTopic } | undefined;
    "app.help": undefined;
    "app.palette": undefined;
    /** Keyboard is available on macOS only. */
    "app.settings": { section?: "look" | "machines" | "alerts" | "updates" | "privacy" | "keyboard" } | undefined;
    "app.check_updates": undefined;
    "app.download_update": undefined;
    "app.feedback": { message?: string; from?: "person" | "agent" } | undefined;
    "app.restart": undefined;
    "app.update": undefined;
    "app.theme": { name: string };
    "app.welcome": undefined;
    "app.whats_new": undefined;
    "app.zoom_in": undefined;
    "app.zoom_out": undefined;
    "app.zoom_reset": undefined;
    /** macOS only */
    "app.quit": undefined;
    "app.hide": undefined;
    "app.hide_others": undefined;
    "app.show_all": undefined;
    "mod.open": { name: string };
    "terminal.open": { argv?: string[]; place?: "tab" | "right" | "down"; name?: string; folder?: string } | undefined;
    "terminal.show": { terminal: string };
    "terminal.send_key": { terminal?: string; keys: string };
    "terminal.select_all": { terminal?: string } | undefined;
    "terminal.clear_selection": { terminal?: string } | undefined;
    "terminal.adjust_selection": { terminal?: string; direction: Direction | "page_up" | "page_down" | "home" | "end" | "line_start" | "line_end" };
    /** Linux terminal service only */
    "terminal.pin": { terminal: string; pinned: boolean };
    "terminal.keep": { terminal: string };
    "terminal.peek": { terminal: string };
    "space.new": { focus?: boolean } | undefined;
    "space.close": { id?: string; confirmed?: boolean } | undefined;
    "space.move": { id?: string; index: number };
    "space.rename": { id?: string; name: string };
    "space.select": { id: string } | { index: number };
    "space.next": undefined;
    "space.prev": undefined;
    "tab.new": { focus?: boolean } | { mod: string; props?: Json } | undefined;
    "tab.close": { id?: string; confirmed?: boolean } | undefined;
    "tab.move": { id?: string } & ({ index: number } | { by: number });
    "tab.rename": { id?: string; name: string };
    "tab.select": { id: string } | { index: number };
    "tab.next": undefined;
    "tab.prev": undefined;
    "tab.settle": { id?: string } | undefined;
    "tab.unsettle": { id?: string } | undefined;
    "window.minimize": undefined;
    "window.maximize": undefined;
    "window.close": undefined;
    "window.restart": undefined;
    /** Close the calling tab or split. Other surfaces report "unsupported". */
    "view.close": undefined;
    "window.set_title": { title: string };
    "window.set_visible": { visible: boolean };
    "programs.check": undefined;
    "agent.focus": { address: string } | { terminal: string };
    "agent.next": undefined;
    "agent.prev": undefined;
    "agent.select": { index: number };
    "agent.order": { addresses: string[] };
    "agent.peek": { address: string };
    "agent.keep": { address: string };
    /** Requires sessions.control. IDs come from features.sessions. */
    "session.change":
      | { action: "newSpace" | "newTab" }
      | { action: "select" | "files" | "changes"; id: string }
      | { action: "rename"; id: string; name: string }
      | { action: "move"; id: string; index: number };
    "agent.pin": { address: string; pinned: boolean };
    "agent.label": { address: string; label: string };
    "pane.focus": PaneTarget | { terminal: string } | undefined;
    "pane.go": { direction: Direction };
    "pane.close": PaneTarget | undefined;
    /** Reports "unsupported" for the only pane. */
    "pane.zoom": PaneTarget | undefined;
    "pane.swap": PaneTarget & ({ direction: Direction } | { target: string });
    /** Returns { editor, version, start, end, text, readOnly }. All offsets are absolute UTF-8 bytes. */
    "editor.visible": undefined;
    "editor.replace": { editor: string; version: number; start: number; end: number; text: string };
    /** Replaces this copy's swatches. An optional exclusive end makes the literal clickable. Clicks enqueue editor.swatch with index, offset, editor, version, x and y. Changes enqueue editor.changed. */
    "editor.decorate": { editor: string; version: number; swatches: { offset: number; end?: number; color: string }[] };
    /** An empty name clears it. Up to 80 characters. */
    "pane.rename": PaneTarget & { name: string };
    /** Moves the nearest border along that axis. The default is 40. */
    "pane.resize": PaneTarget & { direction: Direction; px?: number };
    "diagnostics.open": undefined;
    "notification.show": {
      level?: "info" | "warning" | "error";
      icon?: "check" | "bell" | "warning";
      timeoutMs?: number;
      action?: "diagnostics.open";
    } & (
      | { acknowledged: true; eventId: string }
      | ({ title: string; body?: string } | { title?: string; body: string } | { message: string })
        & ({ event?: undefined; eventId?: string } | { event: "done" | "blocked"; eventId: string })
    );
    "feedback.open": undefined;
    "privacy.status": undefined;
    "pane.split": SplitArgs | undefined;
    "tab.open": TabArgs | undefined;
    "modal.open": ViewArgs | undefined;
    "overlay.open": (ViewArgs & { options?: OverlayOptions }) | undefined;
    "overlay.close": { id?: string } | undefined;
  }

  export interface CommandFailure {
    readonly code: "unknown_command" | "permission_denied" | "invalid_arguments"
      | "invalid_target" | "snapshot_unavailable" | "stale_context" | "unsupported"
      | "file_unavailable" | "stale_version" | "open_failed" | "field_locked" | "queue_unavailable" | "batch_cancelled";
    readonly message: string;
  }

  export type CommandResult<T> =
    | { ok: true; value: T }
    | { ok: false; error: CommandFailure };

  type CommandArguments<C extends keyof HostCommandArgs> =
    undefined extends HostCommandArgs[C]
      ? [args?: HostCommandArgs[C], windowId?: string]
      : [args: HostCommandArgs[C], windowId?: string];

  export function run<C extends keyof HostCommandArgs>(
    command: C,
    ...args: undefined extends HostCommandArgs[C] ? [args?: HostCommandArgs[C]] : [args: HostCommandArgs[C]]
  ): void;

  export const commands: {
    /** Discover the schemas granted to this mod. */
    (): CommandSchema[];
    readonly run: typeof run;
    /** Queue from a click or job; the result arrives after the callback returns. */
    call(command: "terminal.rows", args: HostCommandArgs["terminal.rows"]): Promise<CommandResult<TerminalSnapshot["rows"] | null>>;
    call(command: "editor.visible"): Promise<CommandResult<{ editor: string; version: number; start: number; end: number; text: string; readOnly: boolean }>>;
    call(command: "terminal.snapshot", ...args: CommandArguments<"terminal.snapshot">): Promise<CommandResult<TerminalSnapshot>>;
    call(command: "overlay.open", ...args: CommandArguments<"overlay.open">): Promise<CommandResult<{ accepted: true; id: string }>>;
    call(command: "layout.list"): Promise<CommandResult<{
      active: string | null;
      layouts: { id: string; title: string; preview: string }[];
    }>>;
    call(command: "commands.list", ...args: CommandArguments<"commands.list">): Promise<CommandResult<CommandSchema[]>>;
    call<T extends SnapshotTopic>(command: "host.snapshot", args: { topic: T }, windowId?: string): Promise<CommandResult<HostSnapshots[T]>>;
    call(command: "host.snapshot", args?: { topic?: undefined }, windowId?: string): Promise<CommandResult<Partial<HostSnapshots>>>;
    call(command: "privacy.status"): Promise<CommandResult<{ usageMetrics: false; diagnosticUploads: false }>>;
    call<C extends Exclude<keyof HostCommandArgs, "privacy.status" | "commands.list" | "host.snapshot" | "terminal.rows" | "terminal.snapshot" | "editor.visible" | "layout.list">>(
      command: C, ...args: CommandArguments<C>
    ): Promise<CommandResult<{ accepted: true }>>;
  };
  /**
   * The editor's panes in layout order, with the panes.read grant. Reads and
   * subscribes during render. A layout can draw a mod as each pane's header;
   * that copy's props() have `pane` and `terminal` to look itself up with.
   */
  export function panes(): PaneInfo[];
  /** The active authored layout, without overrides, with the layouts.read grant. */
  export function layout(): Json;
  /**
   * The active layout's option choices, with the layouts.read grant. Reads and
   * subscribes during render. Empty if there is no active layout or no option.
   * A choice is reported even while a missing mod forces another position.
   */
  export function layoutOptions(): LayoutOptions;
  export const diagnostics: { summary(): { errors: number; warnings: number } };
}

/** Also available as a named import from "jeg". */
declare const localStorage: import("jeg").LocalStorage;

declare module "gpui-kit" {
  /** Half-open UTF-16 code unit offsets in the original source. */
  export interface SourceRange { readonly start: number; readonly end: number }
  export interface ControlSettings {
    wrap?: boolean;
    autoIndent?: boolean;
    lineNumbers?: boolean;
    folded?: boolean;
    /** Markdown only. Sorted, non-overlapping source ranges. */
    highlights?: readonly SourceRange[];
    onChange?(value: string, cx: ViewContext): void;
    onSelectionChange?(range: SourceRange | null, cx: ViewContext): void;
  }
  export interface ControlOptions extends ControlSettings {
    language?: string;
    /** Markdown only. Defaults to false. */
    parseHtml?: boolean;
  }
  export interface Control {
    readonly value: string;
    /** Cleared on unmount. The text value survives remounting. */
    readonly selection: SourceRange | null;
    render(settings?: ControlSettings): Element;
    focus(cx: ViewContext): void;
    blur(cx: ViewContext): void;
    release(cx: ViewContext): void;
  }
  export function input(text?: string, options?: ControlOptions): Control;
  export function textarea(text?: string, options?: ControlOptions): Control;
  export function markdown(source: string, options?: ControlOptions): Control;
  export function code(source: string, options?: ControlOptions): Control;
  export function editor(source: string, options?: ControlOptions): Control;
  export function button(id: string, label: string | Element, handler: (event: ClickEvent, cx: ViewContext) => void): Element;
  export function toggle(id: string, checked: boolean, handler: (checked: boolean, cx: ViewContext) => void): Element;
  export function checkbox(id: string, checked: boolean, handler: (checked: boolean, cx: ViewContext) => void): Element;
}

declare module "gpui-kit" {
  /** A mod.json links entry. Omit action to call link.js. */
  export interface TerminalLinkRule {
    kind: "file" | "url";
    pattern: string;
    action?: "handled" | "pass";
  }
  export interface TerminalLink {
    original: string;
    rule: number;
    source: {
      machine: string;
      terminal: number;
      cwd: string | null;
      pane: number | null;
      tab: number;
      workspace: number;
    };
    target: { kind: "url"; url: string } | {
      kind: "file";
      path: string;
      verified: string | null;
      anchor: {
        line: number | null;
        column: number | null;
        endLine: number | null;
        endColumn: number | null;
      } | null;
    };
  }
  export type HandleLink = (link: TerminalLink) => "handled" | "pass";
}

/** File formats for the offline Jeg CLI. No runtime module or install API. */
declare namespace JegSharing {
  interface PackageManifest {
    version: 1;
    id: string;
    mods?: string[];
    layouts?: string[];
    effects: string[];
  }
  type SuggestedKeys = Record<string, { mod: string; command: string; args?: unknown }>;
  type Archive = [relativePath: string, bytes: number[]][];
}
