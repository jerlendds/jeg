use anyhow::{Context as _, Result, bail, ensure};
use gpui::{Pixels, Point};
use rquickjs::context::intrinsic;
use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::{CatchResultExt, Context, Ctx, Error, Function, Module, Persistent, Runtime};
use serde::Deserialize;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_millis(20);
const MAX_OUTPUT: usize = 256 * 1024;
const DRIVER: &str = "@jeg/driver";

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
        #[serde(default)]
        pointer: bool,
        callback: Option<usize>,
        #[serde(rename = "dragCallback")]
        drag_callback: Option<usize>,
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
            for child in children {
                child.validate(remaining)?;
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub struct Click {
    pub dirty: bool,
    pub requests: Vec<Request>,
}

#[derive(Deserialize)]
pub struct Drag {
    pub dirty: bool,
    pub accepted: bool,
}

#[derive(Deserialize)]
pub struct Request {
    pub command: String,
    #[serde(default)]
    pub args: Value,
}

struct ModResolver;

impl Resolver for ModResolver {
    fn resolve<'js>(
        &mut self,
        _: &Ctx<'js>,
        base: &str,
        name: &str,
        attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        if attributes.is_some() {
            return Err(Error::new_resolving(base, name));
        }
        match name {
            "gpui-kit" | "gpui-base" | "jeg" => Ok(name.into()),
            "@jeg/host" if base == DRIVER || base == "jeg" => Ok(name.into()),
            "@jeg/main" if base == DRIVER => Ok(name.into()),
            _ => Err(Error::new_resolving(base, name)),
        }
    }
}

struct ModLoader(Arc<str>);

impl Loader for ModLoader {
    fn load<'js>(
        &mut self,
        cx: &Ctx<'js>,
        name: &str,
        _: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js>> {
        let source = match name {
            "gpui-kit" => include_str!("api/gpui-kit.js"),
            "gpui-base" => "export { v_flex } from 'gpui-kit';",
            "jeg" => include_str!("api/jeg.js"),
            "@jeg/host" => include_str!("api/host.js"),
            "@jeg/main" => &self.0,
            _ => return Err(Error::new_loading(name)),
        };
        Module::declare(cx.clone(), name, source)
    }
}

pub struct Script {
    // Persistent values must be dropped before the runtime.
    render: Persistent<Function<'static>>,
    click: Persistent<Function<'static>>,
    start_drag: Persistent<Function<'static>>,
    drag: Persistent<Function<'static>>,
    pub titlebar_drag: bool,
    context: Context,
    runtime: Runtime,
    deadline: Arc<Mutex<Instant>>,
}

impl Script {
    pub fn new(source: Arc<str>, props: &Value, snapshot: &str) -> Result<Self> {
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(8 * 1024 * 1024);
        runtime.set_max_stack_size(256 * 1024);
        runtime.set_loader(ModResolver, ModLoader(source));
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

        let props = serde_json::to_string(props)?;
        ensure!(props.len() <= 16 * 1024, "Mod props are too large");
        let (render, click, start_drag, drag, titlebar_drag) = context.with(|cx| {
            (|| {
                let (driver, initialization) =
                    Module::declare(cx.clone(), DRIVER, include_str!("api/driver.js"))?.eval()?;
                // No async tasks are run on behalf of a mod.
                initialization.result::<()>().ok_or(Error::WouldBlock)??;
                let initialize: Function = driver.get("init")?;
                let titlebar_drag = initialize.call::<_, bool>((props.as_str(), snapshot))?;
                let render = Persistent::save(&cx, driver.get::<_, Function>("render")?);
                let click = Persistent::save(&cx, driver.get::<_, Function>("click")?);
                let start_drag = Persistent::save(&cx, driver.get::<_, Function>("startDrag")?);
                let drag = Persistent::save(&cx, driver.get::<_, Function>("drag")?);
                Ok((render, click, start_drag, drag, titlebar_drag))
            })()
            .catch(&cx)
            .map_err(|error| anyhow::anyhow!("{error}"))
        })?;

        ensure!(
            !runtime.is_job_pending(),
            "Async tasks are not supported by UI mods"
        );
        Ok(Self {
            render,
            click,
            start_drag,
            drag,
            titlebar_drag,
            context,
            runtime,
            deadline,
        })
    }

    fn call<T>(&self, call: impl for<'js> FnOnce(Ctx<'js>) -> rquickjs::Result<T>) -> Result<T> {
        *self
            .deadline
            .lock()
            .map_err(|_| anyhow::anyhow!("Script deadline unavailable"))? =
            Instant::now() + DEADLINE;
        let result = self.context.with(|cx| {
            call(cx.clone())
                .catch(&cx)
                .map_err(|error| anyhow::anyhow!("{error}"))
        })?;
        ensure!(
            !self.runtime.is_job_pending(),
            "Async tasks are not supported by UI mods"
        );
        Ok(result)
    }

    fn decode<T: serde::de::DeserializeOwned>(
        &self,
        call: impl for<'js> FnOnce(Ctx<'js>) -> rquickjs::Result<String>,
    ) -> Result<T> {
        let json = self.call(call)?;
        if json.len() > MAX_OUTPUT {
            bail!("UI output is too large");
        }
        serde_json::from_str(&json).context("Invalid UI output")
    }

    pub fn render(&self, snapshot: &str) -> Result<Node> {
        let mut remaining = 512;
        let node: Node = self.decode(|cx| self.render.clone().restore(&cx)?.call((snapshot,)))?;
        node.validate(&mut remaining)?;
        Ok(node)
    }

    pub fn click(&self, index: usize, snapshot: &str) -> Result<Click> {
        let event: Click =
            self.decode(|cx| self.click.clone().restore(&cx)?.call((index, snapshot)))?;
        ensure!(event.requests.len() <= 4, "Too many commands in this event");
        Ok(event)
    }

    pub fn start_drag(&self, callback: Option<usize>) -> Result<()> {
        self.call(|cx| self.start_drag.clone().restore(&cx)?.call((callback,)))
    }

    pub fn drag(
        &self,
        position: Point<Pixels>,
        delta: Point<Pixels>,
        snapshot: &str,
    ) -> Result<Drag> {
        self.decode(|cx| {
            self.drag.clone().restore(&cx)?.call((
                position.x.as_f32(),
                position.y.as_f32(),
                delta.x.as_f32(),
                delta.y.as_f32(),
                snapshot,
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn renders_project_health_and_dispatches_click() -> Result<()> {
        let summary = r#"{"diagnostics":{"errors":2,"warnings":1}}"#;
        let script = Script::new(
            include_str!("project-health/main.js").into(),
            &Value::Null,
            summary,
        )?;
        let Node::Element { children, .. } = script.render(summary)? else {
            bail!("expected an element");
        };
        assert!(matches!(&children[1], Node::Text(text) if text == "2 errors · 1 warning"));
        assert_eq!(
            script.click(0, summary)?.requests[0].command,
            "diagnostics.open"
        );
        let split = script.click(1, summary)?;
        assert_eq!(split.requests[0].command, "pane.split");
        assert_eq!(
            split.requests[0].args,
            json!({
                "direction": "right",
                "mod": "project-health",
                "props": { "inSplit": true }
            })
        );
        assert!(script.render("{}").is_err());
        Ok(())
    }

    #[test]
    fn reuses_view_state_and_invalidates_after_click() -> Result<()> {
        let script = Script::new(
            r#"
            import { View, div } from "gpui-kit";
            export default class Counter extends View {
              init(props) { this.count = props.start; }
              render() {
                return div().id("counter").on_click((event, cx) => {
                  this.count++;
                  cx.notify();
                }).child(this.count);
              }
            }"#
            .into(),
            &json!({ "start": 4 }),
            "{}",
        )?;
        assert!(
            matches!(script.render("{}")?, Node::Element { children, .. }
            if matches!(&children[0], Node::Text(text) if text == "4"))
        );
        assert!(script.click(0, "{}")?.dirty);
        assert!(
            matches!(script.render("{}")?, Node::Element { children, .. }
            if matches!(&children[0], Node::Text(text) if text == "5"))
        );
        Ok(())
    }

    #[test]
    fn denies_unregistered_modules_and_render_time_commands() -> Result<()> {
        for name in ["std", "os", "fs", "@jeg/host", "./other.js"] {
            let source = format!("import '{name}'; export default class {{}}");
            assert!(
                Script::new(source.into(), &Value::Null, "{}").is_err(),
                "{name}"
            );
        }

        let script = Script::new(
            r#"import { run } from "jeg";
                export default class { render() { run("diagnostics.open"); } }"#
                .into(),
            &Value::Null,
            "{}",
        )?;
        assert!(script.render("{}").is_err());
        Ok(())
    }

    #[test]
    fn limits_vm_allocations() -> Result<()> {
        let script = Script::new(
            "export default class { render() { return 'x'.repeat(16 * 1024 * 1024) } }".into(),
            &Value::Null,
            "{}",
        )?;
        let error = script
            .render("{}")
            .err()
            .context("Oversized allocation succeeded")?;
        assert!(error.to_string().contains("out of memory"), "{error:#}");
        Ok(())
    }

    #[test]
    fn aborts_unbounded_init_and_render() -> Result<()> {
        assert!(
            Script::new(
                "while (true) {} export default class {}".into(),
                &Value::Null,
                "{}",
            )
            .is_err()
        );

        let script = Script::new(
            "export default class { render() { while (true) {} } }".into(),
            &Value::Null,
            "{}",
        )?;
        assert!(script.render("{}").is_err());
        Ok(())
    }
}
