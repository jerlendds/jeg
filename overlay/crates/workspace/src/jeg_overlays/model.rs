use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Placement {
    pub owner: String,
    pub key: String,
    pub position: Option<[f32; 2]>,
    pub reopen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<serde_json::Value>,
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Float {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    align: Option<Alignment>,
    edge: Option<Edge>,
    #[serde(default)]
    offset: f32,
    pub(super) peek: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Alignment {
    Start,
    Center,
    End,
}

impl Float {
    pub fn validate(self) -> Result<()> {
        ensure!(
            [self.width, self.height]
                .iter()
                .flatten()
                .all(|v| (48.0..=16384.).contains(v))
                && (0.0..=16384.).contains(&self.offset),
            "invalid floating dimensions"
        );
        ensure!(
            self.peek.is_none_or(|v| self.edge.is_some()
                && (4.0..=self
                    .width
                    .unwrap_or(16384.)
                    .min(self.height.unwrap_or(16384.)))
                    .contains(&v)),
            "invalid drawer peek"
        );
        Ok(())
    }

    pub(super) fn origin(
        self,
        viewport: [f32; 2],
        [width, height]: [f32; 2],
        saved: Option<[f32; 2]>,
        reveal: f32,
    ) -> [f32; 2] {
        let [w, h] = viewport;
        let x = (w - width).max(0.);
        let y = (h - height).max(0.);
        let along = |extent: f32| match self.align {
            None => self.offset,
            Some(Alignment::Start) => 12.,
            Some(Alignment::Center) => extent / 2.,
            Some(Alignment::End) => extent - 12.,
        };
        let inset = if self.align.is_some() && self.peek.is_none() {
            12.
        } else {
            0.
        };
        let [mut left, mut top] = saved.unwrap_or(match self.edge {
            None => [x / 2., y / 2.],
            Some(Edge::Left) => [inset, along(y)],
            Some(Edge::Right) => [x - inset, along(y)],
            Some(Edge::Top) => [along(x), inset],
            Some(Edge::Bottom) => [along(x), y - inset],
        });
        left = left.clamp(0., x);
        top = top.clamp(0., y);
        if let Some(peek) = self.peek {
            let dx = (w.min(width) - peek).max(0.) * (1. - reveal);
            let dy = (h.min(height) - peek).max(0.) * (1. - reveal);
            match self.edge {
                Some(Edge::Left) => left = -dx,
                Some(Edge::Right) => left = x + dx,
                Some(Edge::Top) => top = -dy,
                Some(Edge::Bottom) => top = y + dy,
                None => {}
            }
        }
        [left, top]
    }
}

pub(super) fn snap(value: f32, max: f32) -> f32 {
    let max = max.max(0.);
    if value <= 12. {
        0.
    } else if value >= max - 12. {
        max
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guide_drawer_uses_its_content_size_and_owner_bounds() {
        let drawer: Float =
            serde_json::from_str(r#"{"edge":"left","align":"center","peek":52}"#).unwrap();
        drawer.validate().unwrap();
        assert_eq!(
            drawer.origin([700., 500.], [180., 100.], None, 0.),
            [-128., 200.]
        );
        assert_eq!(
            drawer.origin([700., 600.], [240., 160.], None, 1.),
            [0., 220.]
        );
    }

    #[test]
    fn drawers_and_snap_follow_the_viewport() {
        let mut f = Float {
            width: Some(200.),
            height: Some(120.),
            edge: Some(Edge::Right),
            align: None,
            offset: 900.,
            peek: Some(10.),
        };
        assert_eq!(f.origin([500., 400.], [200., 120.], None, 0.), [490., 280.]);
        assert_eq!(
            f.origin([500., 400.], [200., 120.], None, 0.5),
            [395., 280.]
        );
        assert_eq!(f.origin([100., 100.], [200., 120.], None, 1.), [0., 0.]);
        f.peek = None;
        assert_eq!(
            f.origin([500., 400.], [200., 120.], Some([-20., 600.]), 1.),
            [0., 280.]
        );
        assert_eq!(
            [snap(10., 100.), snap(92., 100.), snap(50., 100.)],
            [0., 100., 50.]
        );
        f.edge = None;
        f.peek = Some(10.);
        assert!(f.validate().is_err());
    }
}

impl Placement {
    pub fn window(
        owner: String,
        options: &Options,
        props: &serde_json::Value,
        position: Option<[f32; 2]>,
    ) -> Option<Self> {
        Some(Self {
            owner,
            key: options.key.clone()?,
            position,
            reopen: options.reopen,
            content: options.reopen.then(|| {
                serde_json::json!({
                    "options": options, "mod": options.target, "props": props,
                })
            }),
        })
    }

    pub fn restore(&self) -> Option<(Options, serde_json::Value)> {
        if !self.reopen {
            return None;
        }
        // Older saved entries only held an owner, key and position.
        let (mut options, props) = if let Some(content) = &self.content {
            let mut options: Options = serde_json::from_value(content["options"].clone()).ok()?;
            options.target = serde_json::from_value(content["mod"].clone()).ok()?;
            (options, content["props"].clone())
        } else {
            (Options::default(), serde_json::Value::Null)
        };
        options.kind = Kind::Window;
        options.key = Some(self.key.clone());
        options.reopen = true;
        options.restoring = true;
        options.valid().then_some((options, props))
    }

    pub(super) fn store(self, entries: &mut Vec<Self>) -> Result<()> {
        if let Some(old) = entries
            .iter_mut()
            .find(|p| p.owner == self.owner && p.key == self.key)
        {
            *old = self;
        } else {
            ensure!(entries.len() < 128, "too many saved windows");
            entries.push(self);
        }
        Ok(())
    }
}
#[derive(Default, Clone, Copy, Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Overlay,
    Popup,
    Dialog,
    Window,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frame {
    Default,
    None,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    #[serde(default)]
    pub kind: Kind,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub layout: Option<serde_json::Value>,
    pub frame: Option<Frame>,
    #[serde(alias = "at")]
    pub anchor: Option<[f32; 2]>,
    #[serde(default)]
    pub frameless: bool,
    pub key: Option<String>,
    #[serde(default, alias = "keep")]
    pub reopen: bool,
    #[serde(skip)]
    pub restoring: bool,
    #[serde(skip)]
    pub target: Option<String>,
}

impl Options {
    pub fn valid(&self) -> bool {
        (self.kind != Kind::Popup || self.anchor.is_some())
            && [self.width, self.height]
                .into_iter()
                .flatten()
                .all(|v| (1.0..=16384.).contains(&v))
            && self
                .layout
                .as_ref()
                .is_none_or(|root| self.kind == Kind::Window && super::embedded(root).is_ok())
            && self.anchor.is_none_or(|a| a.iter().all(|v| v.is_finite()))
            && (!self.frameless || self.frame.is_none())
            && (!self.reopen || self.key.is_some())
            && self.key.as_ref().is_none_or(|key| {
                self.kind == Kind::Window && !key.trim().is_empty() && key.len() <= 96
            })
    }
}

/// Windows are always visible. The last transient is painted above all of them.
pub struct Entry<I, T> {
    pub id: I,
    pub owner: String,
    pub kind: Kind,
    pub key: Option<String>,
    pub node: T,
}

pub struct Stack<I, T> {
    pub nodes: Vec<Entry<I, T>>,
}

impl<I, T> Default for Stack<I, T> {
    fn default() -> Self {
        Self { nodes: Vec::new() }
    }
}

impl<I: Copy + Eq + std::fmt::Display, T> Stack<I, T> {
    pub fn keyed(&self, owner: &str, key: &str) -> Option<&Entry<I, T>> {
        self.nodes
            .iter()
            .find(|e| e.owner == owner && e.key.as_deref() == Some(key))
    }
    pub fn top(&self) -> Option<&Entry<I, T>> {
        self.nodes.iter().rev().find(|e| e.kind != Kind::Window)
    }
    pub fn scene(&self) -> impl Iterator<Item = &Entry<I, T>> {
        self.nodes
            .iter()
            .filter(|e| e.kind == Kind::Window)
            .chain(self.top())
    }
    pub fn visible(&self, id: I) -> bool {
        self.scene().any(|e| e.id == id)
    }
    pub fn owned(&self, owner: &str, id: &str) -> Option<usize> {
        self.nodes
            .iter()
            .position(|e| e.owner == owner && e.id.to_string() == id)
    }
    pub fn raise(&mut self, id: I) -> bool {
        let Some(index) = self
            .nodes
            .iter()
            .position(|e| e.id == id && e.kind == Kind::Window)
        else {
            return false;
        };
        let entry = self.nodes.remove(index);
        self.nodes.push(entry);
        true
    }
}

#[cfg(test)]
mod scene_tests {
    use super::*;
    #[test]
    fn windows_raise_below_transients_and_reveal_live_state() {
        let mut stack = Stack::default();
        for (id, kind) in [
            Kind::Overlay,
            Kind::Window,
            Kind::Window,
            Kind::Popup,
            Kind::Dialog,
        ]
        .into_iter()
        .enumerate()
        {
            stack.nodes.push(Entry {
                id,
                kind,
                owner: "one".into(),
                key: None,
                node: vec![id],
            });
        }
        let scene =
            |stack: &Stack<usize, Vec<usize>>| stack.scene().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!(scene(&stack), [1, 2, 4]);
        stack.nodes[0].node.push(9);
        assert!(!stack.visible(0));
        assert!(stack.raise(1));
        assert_eq!(scene(&stack), [2, 1, 4]);
        assert_eq!(stack.owned("other", "4"), None);
        for id in ["4", "3"] {
            let i = stack.owned("one", id).unwrap();
            stack.nodes.remove(i);
        }
        assert_eq!(scene(&stack), [2, 1, 0]);
        assert_eq!(stack.top().unwrap().node, [0, 9]);
    }

    #[test]
    fn records_are_owner_scoped_and_reopen_is_explicit() {
        let mut records = Vec::new();
        let mut p = Placement {
            owner: "a".into(),
            key: "tools".into(),
            position: Some([10., 20.]),
            reopen: true,
            content: None,
        };
        p.clone().store(&mut records).unwrap();
        p.reopen = false;
        p.clone().store(&mut records).unwrap();
        p.owner = "b".into();
        p.reopen = true;
        p.store(&mut records).unwrap();
        let disk = serde_json::to_vec(&records).unwrap();
        let restored: Vec<Placement> = serde_json::from_slice(&disk).unwrap();
        assert_eq!(restored.len(), 2);
        assert!(!restored[0].reopen);
        assert_eq!(restored[0].position, Some([10., 20.]));
        assert!(restored[1].reopen);
    }

    #[test]
    fn kept_terminal_window_round_trip() {
        let input = serde_json::json!({
            "kind":"window", "key":"tools", "keep":true, "at":[32,48],
            "width":600,"height":400,"frame":"none",
            "layout":{"type":"column","children":[
                {"type":"block","size":{"px":28},"content":{"mod":"my-titlebar"}},
                {"type":"block","content":{"terminal":"t7"}}
            ]}
        });
        let options: Options = serde_json::from_value(input.clone()).unwrap();
        assert!(options.valid());
        let placement = Placement::window(
            "owner".into(),
            &options,
            &serde_json::Value::Null,
            Some([76., 80.]),
        )
        .unwrap();
        let mut disk: Placement =
            serde_json::from_slice(&serde_json::to_vec(&placement).unwrap()).unwrap();
        let (restored, _) = disk.restore().unwrap();
        assert!(restored.restoring);
        assert_eq!(disk.position, Some([76., 80.]));
        disk.reopen = false;
        assert!(disk.restore().is_none());
        assert!(restored.valid() && restored.reopen);
        assert_eq!(restored.anchor, Some([32., 48.]));
        assert_eq!(restored.layout.as_ref(), Some(&input["layout"]));
        for (field, bad) in [
            ("key", serde_json::Value::Null),
            ("width", serde_json::json!(0)),
            ("height", serde_json::json!(16385)),
            ("frame", serde_json::json!("missing")),
            ("kind", serde_json::json!("dialog")),
            (
                "layout",
                serde_json::json!({"type":"block","content":{"tab":"active"}}),
            ),
            (
                "layout",
                serde_json::json!({"type":"block","content":{"terminal":"t7","mod":"bad"}}),
            ),
        ] {
            let mut value = input.clone();
            value[field] = bad;
            assert!(
                !serde_json::from_value::<Options>(value).is_ok_and(|o| o.valid()),
                "{field}"
            );
        }
    }

    #[test]
    fn validate_options() {
        let valid = |s| serde_json::from_str::<Options>(s).is_ok_and(|o| o.valid());
        assert!(valid("{}"));
        assert!(valid(r#"{"kind":"popup","anchor":[-50,300]}"#));
        assert!(valid(r#"{"kind":"dialog","frameless":true}"#));
        assert!(!valid(r#"{"kind":"popup"}"#));
        assert!(!valid(r#"{"kind":"window","reopen":true}"#));
        assert!(!valid(r#"{"kind":"window","key":"  "}"#));
        assert!(!valid(r#"{"kind":"dialog","key":"k"}"#));
        assert!(!valid(r#"{"restoring":true}"#));
    }
}
