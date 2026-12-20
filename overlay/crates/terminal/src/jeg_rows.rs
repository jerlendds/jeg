use crate::{Cell, Terminal};
use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line},
};

pub struct TerminalRow {
    pub line: usize,
    pub wrap: bool,
    pub cells: Vec<(usize, usize, String)>,
}

impl Terminal {
    /// Absolute rows, with zero at the oldest retained line, like terminal.select.
    pub fn jeg_rows(&self, from: usize, count: usize) -> Vec<TerminalRow> {
        let term = self.term.lock_unfair();
        let grid = term.grid();
        let end = from.saturating_add(count.min(128)).min(grid.total_lines());
        (from..end)
            .map(|line| {
                let row = &grid[Line(line as i32 - grid.history_size() as i32)];
                let mut cells = Vec::with_capacity(grid.columns());
                let mut wrap = false;
                for column in 0..grid.columns() {
                    let cell = Cell {
                        cell: row[Column(column)].clone(),
                    };
                    wrap |= cell.wraps_line();
                    let width = cell.grid_width();
                    if width != 0 {
                        let mut text = cell.character().to_string();
                        if let Some(extra) = cell.zerowidth() {
                            text.extend(extra);
                        }
                        cells.push((column, width, text));
                    }
                }
                TerminalRow { line, wrap, cells }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Content, Modes, TerminalBounds,
        alacritty::{OutputParser, make_content, new_term, pty_term_config},
        terminal_settings::AlternateScroll,
    };

    #[test]
    fn graphics_commands_do_not_leak_payload_into_placeholder_cells() {
        let (tx, _rx) = futures::channel::mpsc::unbounded();
        let term = new_term(
            &pty_term_config(100, Default::default()),
            TerminalBounds::default(),
            tx,
            AlternateScroll::On,
            0,
        );
        let mut term = term.lock();
        let mut parser = OutputParser::new();
        let stream = concat!(
            "\x1b_Ga=T,f=24,s=1,v=1,i=42;////\x1b\\",
            "\x1b_Ga=p,i=42,U=1,c=1,r=1;\x1b\\",
            "\x1b[38;5;42m\u{10eeee}\u{305}\u{305}\x1b[0mX",
        );
        for chunk in stream.as_bytes().chunks(3) {
            parser.advance(&mut term, chunk);
        }
        let screen = make_content(&term, &Content::default());
        assert_eq!(screen.cells[0].character(), '\u{10eeee}');
        assert_eq!(
            screen.cells[0].zerowidth(),
            Some(&['\u{305}', '\u{305}'][..])
        );
        assert_eq!(screen.cells[1].character(), 'X');
    }

    #[test]
    fn live_parser_negotiates_and_restores_key_events_across_chunks() {
        let (tx, _rx) = futures::channel::mpsc::unbounded();
        let term = new_term(
            &pty_term_config(100, Default::default()),
            TerminalBounds::default(),
            tx,
            AlternateScroll::On,
            0,
        );
        let mut term = term.lock();
        let mut parser = OutputParser::new();
        let flags = Modes::REPORT_EVENT_TYPES | Modes::REPORT_ALL_KEYS | Modes::DISAMBIGUATE;
        for byte in b"\x1b[>11u" {
            parser.advance(&mut term, &[*byte]);
        }
        let screen = make_content(&term, &Content::default());
        assert!(screen.mode.contains(flags));
        parser.advance(&mut term, b"\x1b[<u");
        assert!(!make_content(&term, &screen).mode.intersects(flags));
    }
}
