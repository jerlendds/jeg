declare module "gpui-kit" {
  /** Valid only during the synchronous part of the callback that received it. */
  export interface ViewContext {
    readonly visible: boolean;
    /** True in a probe that will never dispatch jobs or host effects. */
    readonly checking: boolean;
    /** In render, invalidate this view when the topic changes. */
    subscribe(topic: import("jeg").SnapshotTopic | "visibility" | "local_storage" | "shared"): void;
    notify(): void;
    /** Queue a one-shot job for a future turn. Available in init, clicks and jobs. */
    task(callback: JobCallback): number;
    /** One-shot timer; delays are whole milliseconds, clamped to at least 16 ms. */
    after(delayMs: number, callback: JobCallback): number;
    cancel(jobId: number): boolean;
  }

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

  export interface Element {
    id(key: string): this;
    gap(pixels: number): this;
    p(pixels: number): this;
    cursor_pointer(): this;
    child(value: Element | string | number): this;
    on_click(handler: (event: ClickEvent, cx: ViewContext) => void | Promise<void>): this;
    onDrag(handler: (event: DragEvent, cx: ViewContext) => boolean | void): this;
  }

  /** Live reload creates a fresh instance with the original props. */
  export abstract class View<Props = unknown> {
    init?(props: Props | null, cx: ViewContext): void | Promise<void>;
    close?(cx: CloseContext): void | Promise<void>;
    abstract render(cx: ViewContext): Element | string | number;
    /** Enables title-bar dragging on overlays. Return false to reject a move. */
    onDrag?(event: DragEvent, cx: ViewContext): boolean | void;
  }

  export function div(): Element;
  export function v_flex(): Element;
}

declare module "gpui-base" {
  export { v_flex } from "gpui-kit";
}

declare module "jeg" {
  export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };

  /** A fresh copy of this view's original props, or null if none were supplied. */
  export function props(): Json;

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

  export interface ViewArgs {
    mod?: string;
    props?: Json;
  }

  export interface TabArgs extends ViewArgs {
    paneId?: string;
  }

  export interface SplitArgs extends TabArgs {
    direction?: "up" | "down" | "left" | "right";
  }

  export interface HostSnapshots {
    diagnostics: { errors: number; warnings: number };
    project: { remote: boolean; roots: { name: string }[] } | null;
    workspace: { projectId: string; paneCount: number } | null;
    focus: { paneId: string | null; active: boolean } | null;
    window: { id: string; visible: boolean; maximized: boolean; fullscreen: boolean } | null;
    settings: { uiFontSize: number; bufferFontSize: number };
    theme: { name: string; appearance: "light" | "dark" };
    layouts: { paneIds: string[]; activeLayout: string | null; authored: Json } | null;
    keys: { bindingCount: number; revision: number };
    features: { [provider: string]: Json };
  }

  export type SnapshotTopic = keyof HostSnapshots;
  /** Reads and subscribes during render. A missing grant throws. */
  export function snapshot<T extends SnapshotTopic>(topic: T): HostSnapshots[T];

  export interface CommandSchema {
    readonly id: string;
    readonly title: string;
    readonly args: Json;
    readonly result: "accepted" | "schemas" | "snapshot" | "layout_catalog";
  }

  export interface HostCommandArgs {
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
    "app.settings": undefined;
    "window.minimize": undefined;
    "window.maximize": undefined;
    "window.close": undefined;
    "window.restart": undefined;
    "window.set_title": { title: string };
    "window.set_visible": { visible: boolean };
    "pane.focus": { paneId?: string } | undefined;
    "diagnostics.open": undefined;
    "notification.show": { message: string };
    "pane.split": SplitArgs | undefined;
    "tab.open": TabArgs | undefined;
    "modal.open": ViewArgs | undefined;
    "overlay.open": ViewArgs | undefined;
  }

  export interface CommandFailure {
    readonly code: "unknown_command" | "permission_denied" | "invalid_arguments"
      | "invalid_target" | "snapshot_unavailable" | "stale_context" | "unsupported"
      | "open_failed" | "queue_unavailable" | "batch_cancelled";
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
    call(command: "layout.list"): Promise<CommandResult<{
      active: string | null;
      layouts: { id: string; title: string; preview: string }[];
    }>>;
    call(command: "commands.list", ...args: CommandArguments<"commands.list">): Promise<CommandResult<CommandSchema[]>>;
    call<T extends SnapshotTopic>(command: "host.snapshot", args: { topic: T }, windowId?: string): Promise<CommandResult<HostSnapshots[T]>>;
    call(command: "host.snapshot", args?: { topic?: undefined }, windowId?: string): Promise<CommandResult<Partial<HostSnapshots>>>;
    call<C extends Exclude<keyof HostCommandArgs, "commands.list" | "host.snapshot" | "layout.list">>(
      command: C, ...args: CommandArguments<C>
    ): Promise<CommandResult<{ accepted: true }>>;
  };
  /** The active authored layout, without overrides, with the layouts.read grant. */
  export function layout(): Json;
  export const diagnostics: { summary(): { errors: number; warnings: number } };
}

/** Also available as a named import from "jeg". */
declare const localStorage: import("jeg").LocalStorage;
