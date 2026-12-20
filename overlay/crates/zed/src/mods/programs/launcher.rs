use super::catalog::Catalog;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shell {
    pub program: String,
    login: bool,
    fish: bool,
}

fn quote(word: &str, fish: bool) -> String {
    let word = if fish {
        word.replace('\\', "\\\\")
    } else {
        word.to_owned()
    };
    format!("'{}'", word.replace('\'', "'\\''"))
}

impl Shell {
    pub fn new(mut program: String, remote: bool) -> Self {
        let name = program.rsplit('/').next().unwrap_or("");
        let fish = name == "fish";
        if !matches!(name, "sh" | "bash" | "zsh" | "dash" | "ksh" | "fish") {
            program = "/bin/sh".into();
        }
        Self {
            program,
            login: remote || cfg!(target_os = "macos"),
            fish,
        }
    }

    fn interactive(&self) -> Vec<String> {
        let mut argv = vec![self.program.clone()];
        if self.login {
            argv.push("-l".into());
        }
        argv.push("-i".into());
        argv
    }

    fn join(&self, args: &[String]) -> String {
        args.iter()
            .map(|s| quote(s, self.fish))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn launch(&self, run: &[String]) -> Vec<String> {
        let mut argv = self.interactive();
        let resume = self.join(&argv);
        let command = self.join(run);
        argv.extend(["-c".into(), format!("{command} || true; exec {resume}")]);
        argv
    }

    pub fn probe(&self, catalog: &Catalog) -> String {
        let mut script = String::new();
        for (_, run) in catalog.launchers() {
            let name = quote(&run[0], self.fish);
            let check = match self.program.rsplit('/').next().unwrap_or("") {
                "fish" => format!("command -sq -- {name}"),
                "bash" => format!("declare -F -- {name} || type -P -- {name}"),
                "zsh" => format!("whence -w -- {name} | grep -Eq ': (function|command|hashed)$'"),
                _ => format!("command -v {name} | grep -v '^alias '"),
            };
            let group = if self.fish {
                format!("begin; {check}; end")
            } else {
                format!("( {check} )")
            };
            script.push_str(&format!(
                "{group} >/dev/null 2>&1 && printf 1 || printf 0; "
            ));
        }
        let mut argv = self.interactive();
        argv.extend([
            "-c".into(),
            format!("printf '\\nJEG:'; {script} printf '\\n'"),
        ]);
        self.join(&argv)
    }
}

#[derive(Debug)]
pub(super) enum Inventory {
    Pending,
    Failed,
    Ready(Instant, Vec<bool>),
}

impl Inventory {
    pub fn parse(output: Option<&[u8]>, count: usize) -> Self {
        let Some(bits) = output
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|s| s.lines().rev().find_map(|s| s.strip_prefix("JEG:")))
            .filter(|bits| bits.len() == count && bits.bytes().all(|b| matches!(b, b'0' | b'1')))
        else {
            return Self::Failed;
        };
        Self::Ready(Instant::now(), bits.bytes().map(|b| b == b'1').collect())
    }

    pub fn needs_probe(&self) -> bool {
        !matches!(self, Self::Pending) && self.current().is_none()
    }

    pub fn current(&self) -> Option<&[bool]> {
        match self {
            Self::Ready(time, bits) if time.elapsed() < Duration::from_secs(60) => Some(bits),
            _ => None,
        }
    }
}
