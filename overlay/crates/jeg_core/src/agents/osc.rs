use super::{Report, Status};

#[derive(Default)]
pub struct Scanner {
    escape: bool,
    payload: Option<Vec<u8>>,
}

impl Scanner {
    pub fn feed(&mut self, bytes: &[u8], mut emit: impl FnMut(Report)) {
        if self.payload.is_none() && !self.escape && !bytes.contains(&27) {
            return;
        }
        for &byte in bytes {
            if std::mem::take(&mut self.escape) {
                if byte == b'\\' {
                    self.finish(&mut emit);
                    continue;
                }
                self.payload = (byte == b']').then(Vec::new);
                if byte != 27 {
                    continue;
                }
            }
            match byte {
                27 => self.escape = true,
                7 => self.finish(&mut emit),
                32..=126 if self.payload.as_ref().is_some_and(|p| p.len() < 96) => {
                    if let Some(p) = &mut self.payload {
                        p.push(byte);
                    }
                }
                _ => self.payload = None,
            }
        }
    }

    fn finish(&mut self, emit: &mut impl FnMut(Report)) {
        let Some(payload) = self.payload.take() else {
            return;
        };
        let Ok(text) = std::str::from_utf8(&payload) else {
            return;
        };
        let Some(fields) = text.strip_prefix("7501;") else {
            return;
        };
        let (program, status) = fields.split_once(';').unwrap_or(("agent", fields));
        if program.is_empty()
            || program.len() > 64
            || !program
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return;
        }
        let status = match status {
            "idle" => Status::Idle,
            "blocked" => Status::Blocked,
            "working" => Status::Working,
            "done" => Status::Done,
            _ => return,
        };
        emit(Report {
            program: program.into(),
            status,
        });
    }
}
