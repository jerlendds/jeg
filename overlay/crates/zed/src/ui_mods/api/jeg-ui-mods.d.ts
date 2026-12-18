declare module "gpui-kit" {
  /** Valid only during the synchronous part of the callback that received it. */
  export interface ViewContext {
    readonly visible: boolean;
    /** True in a probe that will never dispatch jobs or host effects. */
    readonly checking: boolean;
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

  export interface ViewArgs {
    mod?: string;
    props?: Json;
  }

  export interface SplitArgs extends ViewArgs {
    direction?: "up" | "down" | "left" | "right";
  }

  export function run(command: "diagnostics.open"): void;
  export function run(command: "pane.split", args?: SplitArgs): void;
  export function run(command: "tab.open" | "modal.open" | "overlay.open", args?: ViewArgs): void;
  export function run(command: "notification.show", args: { message: string }): void;

  export const commands: { readonly run: typeof run };
  export const diagnostics: { summary(): { errors: number; warnings: number } };
}
