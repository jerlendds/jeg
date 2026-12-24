#[path = "runtime/resolver.rs"]
mod resolver;
#[path = "runtime/scheduler.rs"]
mod scheduler;

use anyhow::{Context as _, Result, bail, ensure};
use gpui::{Pixels, Point};
pub use resolver::Sources;
use resolver::{ModLoader, ModResolver};
use rquickjs::context::intrinsic;
use rquickjs::{CatchResultExt, Context, Ctx, Error, Function, Module, Persistent, Runtime, qjs};
use scheduler::CLOSE_BUDGET;
pub(super) use scheduler::{Pending, Queue};
use serde::Deserialize;
use serde_json::Value;
use std::future::Future;
use std::str::FromStr as _;
use std::sync::{Arc, Mutex, atomic::Ordering};
use std::time::{Duration, Instant};
use ui::IconName;

const VIEW_DEADLINE: Duration = Duration::from_millis(100);
const DEADLINE: Duration = Duration::from_millis(20);
const MAX_MICROTASKS: usize = 64;
const MAX_OUTPUT: usize = 256 * 1024;
const MAX_NODES: usize = 2048;
const DRIVER: &str = "@jeg/driver";

fn deserialize_cursor<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<gpui::CursorStyle>, D::Error> {
    use gpui::CursorStyle::*;
    Ok(Some(match String::deserialize(deserializer)?.as_str() {
        "default" => Arrow,
        "pointer" => PointingHand,
        "text" => IBeam,
        "vertical-text" => IBeamCursorForVerticalLayout,
        "crosshair" => Crosshair,
        "grab" => OpenHand,
        "grabbing" => ClosedHand,
        "not-allowed" => OperationNotAllowed,
        "alias" => DragLink,
        "copy" => DragCopy,
        "context-menu" => ContextualMenu,
        "w-resize" => ResizeLeft,
        "e-resize" => ResizeRight,
        "n-resize" => ResizeUp,
        "s-resize" => ResizeDown,
        "ew-resize" => ResizeLeftRight,
        "ns-resize" => ResizeUpDown,
        "nwse-resize" => ResizeUpLeftDownRight,
        "nesw-resize" => ResizeUpRightDownLeft,
        "col-resize" => ResizeColumn,
        "row-resize" => ResizeRow,
        _ => return Err(serde::de::Error::custom("unsupported cursor style")),
    }))
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Node {
    Text(String),
    Element {
        #[serde(default)]
        column: bool,
        #[serde(default)]
        key: String,
        #[serde(default)]
        spacing: f32,
        #[serde(default)]
        padding: f32,
        #[serde(default, deserialize_with = "deserialize_cursor")]
        cursor: Option<gpui::CursorStyle>,
        callback: Option<usize>,
        #[serde(rename = "dragCallback")]
        drag_callback: Option<usize>,
        #[serde(default)]
        style: Style,
        motion: Option<super::motion::Motion>,
        drawing: Option<Arc<Drawing>>,
        #[serde(rename = "imageKey")]
        image_key: Option<String>,
        glyph: Option<String>,
        hint: Option<String>,
        control: Option<Box<super::controls::Spec>>,
        widget: Option<super::controls::Widget>,
        #[serde(default)]
        checked: bool,
        #[serde(default)]
        bindings: super::elements::Bindings,
        children: Vec<Node>,
    },
}

impl Node {
    fn validate(&self, remaining: &mut usize) -> Result<()> {
        ensure!(*remaining > 0, "UI tree is too large");
        *remaining -= 1;
        if let Self::Element {
            key,
            callback,
            drag_callback,
            drawing,
            motion,
            control,
            glyph,
            bindings,
            children,
            ..
        } = self
        {
            ensure!(
                key.len() <= 256
                    && callback.is_none_or(|idx| idx < 512)
                    && drag_callback.is_none_or(|idx| idx < 512),
                "Invalid UI event handle"
            );
            if let Some(control) = control {
                control.validate()?;
            }
            if let Some(motion) = motion {
                motion.validate(glyph.is_some())?;
            }
            bindings.validate(key)?;
            if let Some(drawing) = drawing {
                drawing.validate()?;
            }
            if let Some(glyph) = glyph {
                ensure!(IconName::from_str(glyph).is_ok(), "Unknown icon {glyph:?}");
            }
            for child in children {
                child.validate(remaining)?;
            }
        }
        Ok(())
    }
}

use super::commands::Request;
use super::element::{Drawing, Style};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Live,
    Check,
}

struct Vm {
    context: Context,
    runtime: Runtime,
    deadline: Arc<Mutex<Instant>>,
    budget: Duration,
    next_memory_check: std::cell::Cell<Instant>,
}

impl Vm {
    fn new() -> Result<Self> {
        let runtime = Runtime::new()?;
        runtime.set_max_stack_size(256 * 1024);
        let context = Context::custom::<(
            intrinsic::Eval,
            intrinsic::Json,
            intrinsic::Promise,
            intrinsic::MapSet,
        )>(&runtime)?;
        let deadline = Arc::new(Mutex::new(Instant::now() + DEADLINE));
        runtime.set_interrupt_handler(Some(Box::new({
            let deadline = deadline.clone();
            move || {
                deadline
                    .lock()
                    .is_ok_and(|deadline| Instant::now() >= *deadline)
            }
        })));
        Ok(Self {
            context,
            runtime,
            deadline,
            budget: DEADLINE,
            next_memory_check: std::cell::Cell::new(Instant::now()),
        })
    }

    fn call<T>(&self, call: impl for<'js> FnOnce(Ctx<'js>) -> rquickjs::Result<T>) -> Result<T> {
        // A single JS allocation can exhaust memory before the next interrupt.
        // Allow growth from the live heap, leaving headroom for the editor.
        let now = Instant::now();
        if now >= self.next_memory_check.get() {
            self.next_memory_check.set(now + Duration::from_secs(1));
            let mut system = sysinfo::System::new();
            system.refresh_memory();
            if system.total_memory() != 0 {
                let mut available = system.available_memory();
                if let Some(group) = system.cgroup_limits() {
                    available = available.min(group.free_memory);
                }
                let used = self.runtime.memory_usage().malloc_size.max(0) as u64;
                let limit = used.saturating_add(available / 2);
                self.runtime
                    .set_memory_limit(limit.try_into().unwrap_or(usize::MAX));
            }
        }
        *self.deadline.lock().expect("mod deadline lock poisoned") = Instant::now() + self.budget;
        self.context.with(|cx| {
            (|| {
                let result = call(cx.clone())?;
                drain_microtasks(&cx)?;
                Ok(result)
            })()
            .catch(&cx)
            .map_err(|error| anyhow::anyhow!("{error}"))
        })
    }
}

fn drain_microtasks(cx: &Ctx<'_>) -> rquickjs::Result<()> {
    // rquickjs only exposes an unbounded drain on a synchronous VM. Step the
    // queue under Context::with's runtime lock; this VM has exactly one context
    // and exposes no Rust callbacks that could panic from a queued job.
    unsafe {
        let runtime = qjs::JS_GetRuntime(cx.as_raw().as_ptr());
        for _ in 0..MAX_MICROTASKS {
            let mut context = std::ptr::null_mut();
            match qjs::JS_ExecutePendingJob(runtime, &mut context) {
                0 => return Ok(()),
                result if result < 0 => return Err(Error::Exception),
                _ => {}
            }
        }
        if qjs::JS_IsJobPending(runtime) {
            return Err(Error::new_from_js_message(
                "Promise queue",
                "mod callback",
                "microtask limit exceeded",
            ));
        }
    }
    Ok(())
}

pub struct Script {
    // Persistent values must be dropped before the runtime.
    render: Persistent<Function<'static>>,
    complete: Persistent<Function<'static>>,
    click: Persistent<Function<'static>>,
    start_drag: Persistent<Function<'static>>,
    drag: Persistent<Function<'static>>,
    fire: Persistent<Function<'static>>,
    key: Persistent<Function<'static>>,
    enqueue: Persistent<Function<'static>>,
    pending: Persistent<Function<'static>>,
    close: Persistent<Function<'static>>,
    pub titlebar_drag: bool,
    pub handles_keys: bool,
    mode: Mode,
    vm: Vm,
}

impl Script {
    pub fn new(source: Arc<Sources>, props: &Value, snapshot: &str, mode: Mode) -> Result<Self> {
        let mut vm = Vm::new()?;
        vm.budget = VIEW_DEADLINE;
        let resolver = ModResolver::default();
        let sealed = resolver.seal_flag();
        vm.runtime.set_loader(resolver, ModLoader::Snapshot(source));
        let props = serde_json::to_string(props)?;
        ensure!(props.len() <= 16 * 1024, "Mod props are too large");
        let (render, click, complete, start_drag, drag, fire, key, enqueue, pending, close, flags) =
            vm.call(|cx| {
                let driver = Module::declare(cx.clone(), DRIVER, include_str!("api/driver.js"))?;
                sealed.store(true, Ordering::Relaxed);
                let (driver, initialization) = driver.eval()?;
                initialization.result::<()>().ok_or_else(|| {
                    Error::new_from_js_message("module", "mod", "top-level await is not supported")
                })??;
                let initialize: Function = driver.get("init")?;
                let flags =
                    initialize.call::<_, u32>((props.as_str(), snapshot, mode == Mode::Check))?;
                let get =
                    |name| Ok::<_, Error>(Persistent::save(&cx, driver.get::<_, Function>(name)?));
                Ok((
                    get("render")?,
                    get("click")?,
                    get("complete")?,
                    get("startDrag")?,
                    get("drag")?,
                    get("fire")?,
                    get("key")?,
                    get("enqueue")?,
                    get("pending")?,
                    get("close")?,
                    flags,
                ))
            })?;

        let script = Self {
            render,
            click,
            complete,
            start_drag,
            drag,
            fire,
            key,
            enqueue,
            pending,
            close,
            titlebar_drag: flags & 1 != 0,
            handles_keys: flags & 2 != 0,
            mode,
            vm,
        };
        // Surface a rejected async init immediately, before installing a copy.
        script.collect_pending(false)?;
        Ok(script)
    }

    fn decode<T: serde::de::DeserializeOwned>(
        &self,
        call: impl for<'js> FnOnce(Ctx<'js>) -> rquickjs::Result<String>,
    ) -> Result<T> {
        let json = self.vm.call(call)?;
        if json.len() > MAX_OUTPUT {
            bail!("UI output is too large");
        }
        serde_json::from_str(&json).context("Invalid UI output")
    }

    pub fn enqueue(&self, payload: &str, snapshot: &str) -> Result<Vec<Request>> {
        self.requests(|cx| self.enqueue.clone().restore(&cx)?.call((payload, snapshot)))
    }

    pub fn render(&self, snapshot: &str) -> Result<Node> {
        self.render_with_metrics(snapshot, "{}")
    }

    pub fn render_with_metrics(&self, snapshot: &str, metrics: &str) -> Result<Node> {
        let mut remaining = MAX_NODES;
        let node: Node =
            self.decode(|cx| self.render.clone().restore(&cx)?.call((snapshot, metrics)))?;
        node.validate(&mut remaining)?;
        Ok(node)
    }

    #[cfg(test)]
    pub fn event(
        &self,
        index: Option<usize>,
        snapshot: &str,
        payload: impl std::borrow::Borrow<Value>,
    ) -> Result<Vec<Request>> {
        self.frame_event(index, snapshot, payload.borrow(), false)
    }

    pub(super) fn frame_event(
        &self,
        index: Option<usize>,
        snapshot: &str,
        payload: &Value,
        previous: bool,
    ) -> Result<Vec<Request>> {
        self.requests(|cx| {
            self.click
                .clone()
                .restore(&cx)?
                .call((index, snapshot, payload.to_string(), previous))
        })
    }

    #[cfg(test)]
    pub fn click(&self, index: usize, snapshot: &str) -> Result<Vec<Request>> {
        self.requests(|cx| self.click.clone().restore(&cx)?.call((index, snapshot)))
    }

    /// `None` means the mod has no key handler, so the key is still unhandled.
    pub fn key(&self, key: &str, snapshot: &str) -> Result<Option<Vec<Request>>> {
        let requests: Option<Vec<Request>> =
            self.decode(|cx| self.key.clone().restore(&cx)?.call((key, snapshot)))?;
        if let Some(requests) = &requests {
            ensure!(requests.len() <= 4, "Too many commands in this event");
        }
        Ok(requests)
    }

    fn requests(
        &self,
        call: impl for<'js> FnOnce(Ctx<'js>) -> rquickjs::Result<String>,
    ) -> Result<Vec<Request>> {
        let requests: Vec<Request> = self.decode(call)?;
        ensure!(requests.len() <= 4, "Too many commands in this event");
        if self.mode == Mode::Check {
            return Ok(Vec::new());
        }
        Ok(requests)
    }

    pub fn complete(&self, ticket: u32, response: &Value) -> Result<()> {
        let response = response.to_string();
        self.vm.call(|cx| {
            self.complete
                .clone()
                .restore(&cx)?
                .call((ticket, response.as_str()))
        })
    }

    pub(super) fn frame_start_drag(&self, callback: Option<usize>, previous: bool) -> Result<()> {
        self.vm.call(|cx| {
            self.start_drag
                .clone()
                .restore(&cx)?
                .call((callback, previous))
        })
    }

    pub fn drag(
        &self,
        position: Point<Pixels>,
        delta: Point<Pixels>,
        snapshot: &str,
    ) -> Result<bool> {
        self.vm.call(|cx| {
            self.drag.clone().restore(&cx)?.call((
                position.x.as_f32(),
                position.y.as_f32(),
                delta.x.as_f32(),
                delta.y.as_f32(),
                snapshot,
            ))
        })
    }

    pub fn pending(&self) -> Result<Pending> {
        self.collect_pending(true)
    }

    fn collect_pending(&self, consume: bool) -> Result<Pending> {
        let pending: Pending =
            self.decode(|cx| self.pending.clone().restore(&cx)?.call((consume,)))?;
        let mut pending = pending.validate()?;
        if self.mode == Mode::Check {
            pending.jobs.clear();
        }
        Ok(pending)
    }

    pub fn fire(&self, id: u32, snapshot: &str) -> Result<Vec<Request>> {
        ensure!(self.mode == Mode::Live, "Check mode cannot run jobs");
        self.requests(|cx| self.fire.clone().restore(&cx)?.call((id, snapshot)))
    }

    pub async fn finish<F: Future<Output = ()>>(
        self,
        now: impl Fn() -> Instant,
        sleep: impl Fn(Duration) -> F,
        authorized: impl Fn() -> bool,
    ) -> Result<()> {
        if self.mode == Mode::Check || !authorized() {
            return Ok(());
        }
        let started = now();
        let elapsed = || now().saturating_duration_since(started);
        self.vm
            .call::<()>(|cx| self.close.clone().restore(&cx)?.call(()))?;
        let mut pending = self.pending()?;
        let mut jobs = std::mem::take(&mut pending.jobs);
        jobs.sort_by_key(|job| job.delay());
        for job in jobs {
            if pending.closed || elapsed() >= CLOSE_BUDGET || job.delay() >= CLOSE_BUDGET {
                break;
            }
            let delay = job.delay().saturating_sub(elapsed());
            if !delay.is_zero() {
                sleep(delay).await;
            }
            if elapsed() >= CLOSE_BUDGET || !authorized() {
                break;
            }
            self.fire(job.id, "{}")?;
            pending = self.pending()?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "runtime/tests.rs"]
mod tests;

pub(super) fn link(code: &str, input: Option<&str>) -> Result<String> {
    let vm = Vm::new()?;
    let started = Instant::now();
    let result = vm.call(|cx| {
        let (module, ready) = Module::declare(cx.clone(), "link.js", code)?.eval()?;
        ready.result::<()>().ok_or_else(|| {
            Error::new_from_js_message("module", "link", "top-level await is not supported")
        })??;
        let handler: Function = module.get("handleLink")?;
        match input {
            Some(input) => handler.call::<_, String>((cx.json_parse(input)?,)),
            None => Ok(String::from("pass")),
        }
    });
    ensure!(
        started.elapsed() < DEADLINE,
        "link.js exceeded 20ms deadline"
    );
    let result = result?;
    ensure!(
        matches!(result.as_str(), "pass" | "handled"),
        "expected handled or pass"
    );
    Ok(result)
}
