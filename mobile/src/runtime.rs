use rquickjs::{
    loader::{BuiltinLoader, BuiltinResolver},
    CatchResultExt, Context, Function, Module, Runtime,
};
use serde::Deserialize;
use std::time::{Duration, Instant};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Node {
    pub text: Option<String>,
    pub drawing: Option<crate::drawing::Drawing>,
    pub column: bool,
    pub items: Vec<Node>,
    pub padding: f32,
    pub spacing: f32,
    pub action: Option<usize>,
    pub style: Style,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
    pub bg: Option<gpui::Rgba>,
    pub text_color: Option<gpui::Rgba>,
    pub rounded: f32,
    pub text_size: Option<f32>,
    pub align: Option<String>,
    pub justify: Option<String>,
    pub absolute: bool,
    pub nowrap: bool,
    pub clip: bool,
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub left: Option<f32>,
    pub top: Option<f32>,
}

impl Node {
    fn validate(&self) -> Result<(), String> {
        if let Some(drawing) = &self.drawing {
            drawing.validate()?;
        }
        self.items.iter().try_for_each(Node::validate)
    }
}

pub struct View {
    context: Context,
    runtime: Runtime,
    pub tree: Node,
}

impl View {
    fn deadline(&self, budget: Duration) {
        let start = Instant::now();
        self.runtime
            .set_interrupt_handler(Some(Box::new(move || start.elapsed() > budget)));
    }

    pub fn load(source: &str) -> Result<Self, String> {
        Self::with_theme(
            source,
            &jeg_theme::provider::builtin(jeg_theme::Appearance::Dark).snapshot,
        )
    }

    pub fn with_theme(source: &str, theme: &jeg_theme::provider::Snapshot) -> Result<Self, String> {
        Self::with_screen(source, theme, None)
    }

    pub(crate) fn with_screen(
        source: &str,
        theme: &jeg_theme::provider::Snapshot,
        screen: Option<(&crate::screens::Screen, &std::path::Path)>,
    ) -> Result<Self, String> {
        if source.len() > 65536 {
            return Err("Maximum source size is 64 KiB".into());
        }
        let runtime = Runtime::new().map_err(|e| e.to_string())?;
        runtime.set_memory_limit(16 * 1024 * 1024);
        runtime.set_max_stack_size(256 * 1024);
        let mut resolver = BuiltinResolver::default();
        let mut loader = BuiltinLoader::default();
        for (name,body) in [
            ("view.js",source),
            ("jeg",include_str!("theme.js")),
            ("gpui-kit",include_str!("../../overlay/crates/zed/src/mods/api/gpui-kit.js")),
            ("@jeg/host","export {};"),
            ("@jeg/elements","export {fail as memo, fail as list, fail as RowHeights, fail as ScrollHandle}; function fail(){throw Error('Lists and memo unavailable on mobile')}"),
            ("@jeg/controls","export {fail as button,fail as checkbox,fail as toggle,fail as input,fail as textarea,fail as markdown,fail as code,fail as editor}; function fail(){throw Error('Desktop controls unavailable on mobile')}"),
        ] {
            resolver.add_module(name);
            loader.add_module(name,body);
        }
        runtime.set_loader(resolver, loader);
        let context = Context::full(&runtime).map_err(|e| e.to_string())?;
        let mut view = Self {
            runtime,
            context,
            tree: Node::default(),
        };
        // On cold Android launches the first import compiles the entire
        // builder library. Keep a single startup budget through first render.
        view.deadline(Duration::from_secs(1));
        view.context.with(|ctx| {
            if let Some((screen, root)) = screen {
                screen
                    .install(&ctx, root)
                    .catch(&ctx)
                    .map_err(|e| e.to_string())?;
            }
            ctx.globals()
                .set(
                    "initialTheme",
                    serde_json::to_string(theme).map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;
            Module::evaluate(ctx.clone(), "driver.js", include_str!("driver.js"))
                .and_then(|p| p.finish::<()>())
                .catch(&ctx)
                .map_err(|e| e.to_string())
        })?;
        view.render(None, None, None)?;
        Ok(view)
    }

    pub fn update(&mut self, action: Option<usize>) -> Result<(), String> {
        self.deadline(Duration::from_millis(150));
        self.render(action, None, None)
    }

    #[cfg(any(test, target_os = "android"))]
    pub fn script_result(&mut self, data: String) -> Result<(), String> {
        self.deadline(Duration::from_millis(150));
        self.render(None, None, Some(data))
    }

    /// Re-render the existing instance. An appearance change must never
    /// re-run module initialization or discard an in-progress interaction.
    pub fn set_theme(&mut self, theme: &jeg_theme::provider::Snapshot) -> Result<(), String> {
        self.deadline(Duration::from_millis(150));
        self.render(
            None,
            Some(serde_json::to_string(theme).map_err(|e| e.to_string())?),
            None,
        )
    }

    fn render(
        &mut self,
        action: Option<usize>,
        appearance: Option<String>,
        script_result: Option<String>,
    ) -> Result<(), String> {
        let json: String = self.context.with(|ctx| {
            ctx.globals()
                .get::<_, Function>("updateView")
                .and_then(|f| f.call((action, appearance, script_result)))
                .catch(&ctx)
                .map_err(|e| e.to_string())
        })?;
        if !json.is_empty() {
            if json.len() > 131072 {
                return Err("View exceeds 128 KiB".into());
            }
            let tree: Node = serde_json::from_str(&json).map_err(|e| e.to_string())?;
            tree.validate()?;
            self.tree = tree;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn view_and_click() {
        let source = include_str!("../view.js");
        assert!(View::load(source).is_ok());
        let mut view = View::load(
            r#"
            import { div } from "gpui-kit";
            export default class {
                render(cx) {
                    return div().child(this.title || "Edit")
                        .on_click(() => {this.title = "Saved"; cx.notify();});
                }
            }"#,
        )
        .unwrap();
        view.update(view.tree.action).unwrap();
        assert_eq!(view.tree.items[0].text.as_deref(), Some("Saved"));
    }

    #[test]
    fn switching_themes_keeps_state_and_exposes_only_public_colors() {
        use jeg_theme::{provider::builtin, Appearance};
        let mut view = View::load(
            r#"
            import { div } from "gpui-kit";
            import { theme, settings, snapshot } from "jeg";
            export default class {
                render(cx) {
                    const t = snapshot("theme");
                    if (Object.keys(t.colors).length !== 39 || t.path || !Object.isFrozen(theme()))
                        throw Error("unexpected snapshot");
                    return div().bg(theme().background).text_color(theme().accent)
                        .child(t.name + "/" + settings().dark + "/" + (this.n || 0))
                        .on_click(() => {this.n = (this.n||0) + 1; cx.notify();});
                }
            }"#,
        )
        .unwrap();
        assert_eq!(view.tree.items[0].text.as_deref(), Some("Jeg Dark/true/0"));
        view.update(view.tree.action).unwrap();
        let light = builtin(Appearance::Light);
        view.set_theme(&light.snapshot).unwrap();
        assert_eq!(
            view.tree.items[0].text.as_deref(),
            Some("Jeg Light/false/1")
        );
        assert_eq!(
            view.tree.style.bg,
            Some(gpui::Rgba::try_from(light.snapshot.colors["background"].as_str()).unwrap())
        );
        view.update(view.tree.action).unwrap();
        assert_eq!(
            view.tree.items[0].text.as_deref(),
            Some("Jeg Light/false/2")
        );
    }

    #[test]
    fn canvas_with_interactive_overlay() {
        let mut view = View::load(
            r##"
            import {canvas,div} from "gpui-kit";
            export default class {
                render(cx) {
                    return canvas(400,300)
                        .line([0,0,40,50],"#fff000",{width:2,dash:[3,2]})
                        .area([0,0,10,0,10,10],"#ffffff22")
                        .rect(0,0,10,10,"#112233",{radius:3})
                        .gradient(0,0,8,8,90,"#112233","#223344")
                        .dot(20,20,3,"#ffffff")
                        .child(div().absolute().left(8).top(9).w(80).h(32)
                            .items_center().justify_center().whitespace_nowrap()
                            .child(this.label || "Open")
                            .on_click(()=>{this.label="Done";cx.notify()}));
                }
            }"##,
        )
        .unwrap();
        assert_eq!(view.tree.drawing.as_ref().unwrap().view, [400., 300.]);
        assert!(view.tree.items[0].style.absolute);
        view.update(view.tree.items[0].action).unwrap();
        assert_eq!(view.tree.items[0].items[0].text.as_deref(), Some("Done"));
    }

    #[test]
    fn rejects_bad_views() {
        for source in [
            "export default {",
            "import 'fs'",
            "import {canvas} from 'gpui-kit'; export default class {render(){return canvas(0,10)}}",
            "while(true){}",
            "import {div} from 'gpui-kit'; export default class {render(){return div().w('bad')}}",
        ] {
            assert!(View::load(source).is_err());
        }
    }
}
