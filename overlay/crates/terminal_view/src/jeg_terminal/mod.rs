//! Commands operate on the addressed native view. Never fall back to the active tab.
use super::*;
use serde_json::{Value, json};
use terminal::{Color, Content};

#[derive(Default)]
pub(crate) struct Surface {
    pub style: Style,
    query: String,
    search: Option<Task<()>>,
    background: Option<Color>,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Style {
    pub scale: f32,
    pub padding: f32,
    pub opacity: f32,
    pub scroll: Option<f32>,
    pub contrast: Option<f32>,
    pub font: Option<String>,
    pub ligatures: Option<bool>,
    pub scrollbar: bool,
    pub rtl: bool,
}

// In grid-order mode, start a fresh shaping run at every strong RTL cell.
// Combining marks remain attached to the same cell in the native renderer.
pub(super) fn is_rtl(c: char) -> bool {
    use unicode_bidi::BidiClass::{AL, R};
    !c.is_ascii() && matches!(unicode_bidi::bidi_class(c), AL | R)
}

impl Default for Style {
    fn default() -> Self {
        Self {
            scale: 1.,
            padding: 0.,
            opacity: 1.,
            scroll: None,
            contrast: None,
            font: None,
            ligatures: None,
            scrollbar: true,
            rtl: true,
        }
    }
}

impl Style {
    fn valid(&self) -> bool {
        (0.5..=3.).contains(&self.scale)
            && (0.0..=64.).contains(&self.padding)
            && (0.0..=1.).contains(&self.opacity)
            && self.scroll.is_none_or(|n| (0.1..=20.).contains(&n))
            && self.contrast.is_none_or(|n| (1.0..=21.).contains(&n))
            && self
                .font
                .as_ref()
                .is_none_or(|s| !s.trim().is_empty() && s.len() <= 128)
    }
}

fn viewport_point(content: &Content, value: &Value) -> Option<Point> {
    let [row, col]: [usize; 2] = serde_json::from_value(value.clone()).ok()?;
    if row >= content.screen_lines || col >= content.columns {
        return None;
    }
    Some(Point::new(row as i32 - content.display_offset as i32, col))
}

fn next_match(matches: &[Range], head: Option<Point>, reverse: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    Some(if reverse {
        head.and_then(|p| matches.iter().rposition(|m| m.end() < p))
            .unwrap_or(matches.len() - 1)
    } else {
        head.and_then(|p| matches.iter().position(|m| m.start() > p))
            .unwrap_or(0)
    })
}

// Only explicitly painted backgrounds count. Require 55% to enter, 45% to stay.
fn dominant(
    colors: impl Iterator<Item = Color> + Clone,
    count: usize,
    previous: Option<Color>,
) -> Option<Color> {
    let (mut candidate, mut votes, mut retained) = (None, 0usize, 0usize);
    for color in colors.clone() {
        if Some(color) == previous {
            retained += 1;
        }
        if votes == 0 {
            candidate = Some(color);
            votes = 1;
        } else if Some(color) == candidate {
            votes += 1;
        } else {
            votes -= 1;
        }
    }
    if count > 0 && retained * 100 >= count * 45 {
        return previous;
    }
    candidate.filter(|c| {
        !terminal::is_default_background_color(*c)
            && colors.filter(|color| color == c).count() * 100 >= count * 55
    })
}

impl TerminalView {
    fn snapshot_grid(&mut self, window: &Window, cx: &App) -> Option<Value> {
        let term = self.terminal.read(cx);
        let c = term.last_content();
        let alternate = c.mode.contains(Modes::ALT_SCREEN);
        let size = c.columns.checked_mul(c.screen_lines)?;
        if size > 65536 {
            return None;
        }
        let mut rows = Vec::new();
        let mut bands = Vec::new();
        let mut cells = c.cells.iter().peekable();
        let color = |color: Color| {
            let h = terminal_element::convert_color(&color, cx.theme());
            [h.h, h.s, h.l, h.a]
        };
        let mut bytes = 0;
        for row in 0..c.screen_lines {
            let line = row as i32 - c.display_offset as i32;
            let mut glyphs = Vec::new();
            let mut wraps = false;
            let mut painted = Vec::new();
            while let Some(cell) = cells.next_if(|cell| cell.point.line <= line) {
                if cell.point.line != line {
                    continue;
                }
                wraps |= cell.wraps_line();
                if alternate && !cell.is_inverse() {
                    painted.push(cell.background());
                }
                let width = cell.grid_width();
                if width == 0 {
                    continue;
                }
                let mut text = cell.character().to_string();
                if let Some(extra) = cell.zerowidth() {
                    text.extend(extra);
                }
                bytes += text.len();
                if bytes > 262144 {
                    return None;
                }
                glyphs.push((cell.point.column, width, text));
            }
            if alternate && let Some(bg) = dominant(painted.into_iter(), c.columns, None) {
                bands.push((row, color(bg)));
            }
            rows.push(json!({"line":line,"wrap":wraps,"cells":glyphs}));
        }
        self.surface.background = alternate
            .then(|| {
                dominant(
                    c.cells
                        .iter()
                        .filter(|cell| !cell.is_inverse())
                        .map(|cell| cell.background()),
                    size,
                    self.surface.background,
                )
            })
            .flatten();
        let selection = c.selection.map(|s| {
            json!({"start":[s.start.line,s.start.column],
            "end":[s.end.line,s.end.column],"block":s.is_block})
        });
        Some(
            json!({"rows":rows,"columns":c.columns,"alternate":alternate,
            "offset":c.display_offset,"history":if alternate {0} else {c.total_lines.saturating_sub(c.screen_lines)},
            "selection":selection,"focused":self.focus_handle.is_focused(window),
            "cellWidth":f32::from(c.terminal_bounds.cell_width),"rowHeight":f32::from(c.terminal_bounds.line_height),
            "background":self.surface.background.map(color),"bands":bands}),
        )
    }

    pub fn jeg_command(
        &mut self,
        command: &str,
        args: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Value> {
        if command == "terminal.snapshot" {
            return self.snapshot_grid(window, cx);
        }
        if self.read_only || !self.focus_handle.is_focused(window) {
            return None;
        }
        let content = self.terminal.read(cx).last_content();
        let alternate = content.mode.contains(Modes::ALT_SCREEN);
        match command {
            "terminal.style" => {
                let style: Style = serde_json::from_value(args["style"].clone()).ok()?;
                if !style.valid() {
                    return None;
                }
                self.surface.style = style;
            }
            "terminal.menu" => self.deploy_context_menu(
                window.mouse_position(),
                content.selection.is_some(),
                window,
                cx,
            ),
            "terminal.paste" => {
                let text = args["text"].as_str()?;
                if text.len() > 65536 || text.contains(['\0', '\x1b']) {
                    return None;
                }
                self.terminal.update(cx, |t, _| t.paste(text));
            }
            "terminal.key" => {
                let key =
                    Keystroke::parse_with_os(args["key"].as_str()?, cx.platform_info().os).ok()?;
                if self.terminal.read(cx).vi_mode_enabled() {
                    return None;
                }
                if !self.process_keystroke(&key, cx) {
                    // Native key-down leaves printable characters to the platform IME.
                    let text = key.with_simulated_ime().key_char?;
                    if text.chars().any(char::is_control) {
                        return None;
                    }
                    self.terminal
                        .update(cx, |term, _| term.input(text.into_bytes()));
                }
            }
            "terminal.search" => {
                let query = args["query"]
                    .as_str()
                    .unwrap_or(&self.surface.query)
                    .to_owned();
                if query.is_empty() || query.len() > 256 {
                    return None;
                }
                let search = Search::new(&query)?;
                let reverse = args["reverse"].as_bool().unwrap_or(false);
                self.surface.query = query;

                let task = self.terminal.update(cx, |t, cx| t.find_matches(search, cx));
                self.surface.search = Some(cx.spawn(async move |view, cx| {
                    let matches = task.await;
                    let _ = view.update(cx, |view, cx| {
                        view.terminal.update(cx, |t, cx| {
                            if t.last_content().mode.contains(Modes::ALT_SCREEN) != alternate {
                                return;
                            }
                            let index = next_match(&matches, t.selection_head, reverse);
                            t.matches = matches;
                            if let Some(i) = index {
                                t.activate_match(i);
                            }
                            cx.notify();
                        });
                        cx.notify();
                    });
                }));
            }
            _ => self.terminal.update(cx, |t, cx| {
                match command {
                    "terminal.scroll" if !alternate => {
                        let lines = args["lines"].as_i64()?;
                        if lines.unsigned_abs() > 1000000 {
                            return None;
                        }
                        if lines < 0 {
                            t.scroll_up_by((-lines) as usize)
                        } else {
                            t.scroll_down_by(lines as usize)
                        }
                    }
                    "terminal.select" => {
                        let anchor = viewport_point(t.last_content(), &args["anchor"])?;
                        let head = viewport_point(t.last_content(), &args["head"])?;
                        if !t.select_cells(anchor, head, args["unit"].as_str().unwrap_or("cell")) {
                            return None;
                        }
                    }
                    "terminal.motion" => {
                        let key =
                            Keystroke::parse_with_os(args["key"].as_str()?, cx.platform_info().os)
                                .ok()?;
                        if !t.vi_mode_enabled()
                            || !matches!(
                                key.key.as_str(),
                                "h" | "j"
                                    | "k"
                                    | "l"
                                    | "left"
                                    | "right"
                                    | "up"
                                    | "down"
                                    | "w"
                                    | "b"
                                    | "e"
                                    | "%"
                                    | "$"
                                    | "0"
                                    | "^"
                                    | "{"
                                    | "}"
                                    | "g"
                                    | "m"
                            )
                        {
                            return None;
                        }
                        t.vi_motion(&key);
                    }
                    "terminal.copy" => t.copy(Some(true)),
                    _ => return None,
                }
                cx.notify();
                Some(())
            })?,
        }
        cx.notify();
        Some(json!({"accepted":true}))
    }
}

#[cfg(test)]
mod tests;
