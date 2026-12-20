use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    programs: BTreeMap<String, Entry>,
    shells: BTreeSet<String>,
    interpreters: BTreeSet<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Entry {
    name: Option<String>,
    icon: Option<String>,
    #[serde(skip)]
    image: Option<Value>,
    tint: Option<bool>,
    tile: Option<String>,
    color: Option<String>,
    r#match: Vec<String>,
    run: Option<Vec<String>>,
}

pub(super) struct Catalog {
    settings: Settings,
    aliases: BTreeMap<String, String>,
}

fn basename(name: &str) -> &str {
    let file = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_start_matches('-');
    file.strip_suffix(".exe").unwrap_or(file)
}

impl Catalog {
    pub(super) fn load(value: Option<&Value>) -> Result<Self> {
        let mut settings: Settings = match value {
            Some(v) => serde_json::from_value(v.clone())?,
            None => Settings::default(),
        };
        settings.shells.extend(
            "bash zsh sh ksh dash fish nu pwsh powershell cmd"
                .split_whitespace()
                .map(String::from),
        );
        settings.interpreters.extend(
            "node python python3 npx bun deno ruby perl"
                .split_whitespace()
                .map(String::from),
        );
        for (id, label, icon, command) in [
            ("shell", "Shell", "terminal", ""),
            ("program", "Program", "code", ""),
            ("agent", "Agent", "terminal", ""),
            ("lazygit", "Lazygit", "code", ""),
            ("vite", "Vite", "code", ""),
            ("vitest", "Vitest", "code", ""),
            ("nvim", "Neovim", "code", ""),
            ("codex", "Codex", "ai_open_ai", "codex --no-daemon"),
            ("claude", "Claude", "ai_claude", "claude"),
            ("cursor", "Cursor", "code", "agent"),
            ("gemini", "Gemini", "ai_gemini", "gemini"),
            ("opencode", "OpenCode", "ai_open_code", "opencode"),
            ("kiro", "Kiro", "terminal", "kiro-cli chat"),
            ("vim", "Vim", "code", ""),
            ("nano", "Nano", "code", ""),
            ("emacs", "Emacs", "code", ""),
            ("hx", "Helix", "code", ""),
            ("micro", "Micro", "code", ""),
            ("code", "VS Code", "code", ""),
            ("zed", "Zed", "code", ""),
            ("jeg", "Jeg", "code", ""),
            ("kak", "Kakoune", "code", ""),
            ("vi", "Vi", "code", ""),
            ("node", "Node.js", "code", ""),
            ("python", "Python", "code", ""),
            ("ruby", "Ruby", "code", ""),
            ("perl", "Perl", "code", ""),
            ("bun", "Bun", "code", ""),
            ("deno", "Deno", "code", ""),
            ("php", "PHP", "code", ""),
            ("lua", "Lua", "code", ""),
            ("java", "Java", "code", ""),
            ("go", "Go", "code", ""),
            ("rustc", "Rust", "code", ""),
            ("dotnet", ".NET", "code", ""),
            ("julia", "Julia", "code", ""),
            ("elixir", "Elixir", "code", ""),
            ("scala", "Scala", "code", ""),
            ("swift", "Swift", "code", ""),
            ("npm", "npm", "code", ""),
            ("yarn", "Yarn", "code", ""),
            ("pnpm", "pnpm", "code", ""),
            ("npx", "npx", "code", ""),
            ("pip", "pip", "code", ""),
            ("uv", "uv", "code", ""),
            ("poetry", "Poetry", "code", ""),
            ("cargo", "Cargo", "code", ""),
            ("rustup", "rustup", "code", ""),
            ("gradle", "Gradle", "code", ""),
            ("mvn", "Maven", "code", ""),
            ("make", "Make", "code", ""),
            ("cmake", "CMake", "code", ""),
            ("ninja", "Ninja", "code", ""),
            ("bazel", "Bazel", "code", ""),
            ("git", "Git", "code", ""),
            ("gh", "GitHub CLI", "code", ""),
            ("glab", "GitLab CLI", "code", ""),
            ("tig", "Tig", "code", ""),
            ("jj", "Jujutsu", "code", ""),
            ("rg", "ripgrep", "code", ""),
            ("fd", "fd", "code", ""),
            ("fzf", "fzf", "code", ""),
            ("bat", "bat", "code", ""),
            ("eza", "eza", "code", ""),
            ("jq", "jq", "code", ""),
            ("yq", "yq", "code", ""),
            ("curl", "curl", "code", ""),
            ("wget", "Wget", "code", ""),
            ("rsync", "rsync", "code", ""),
            ("ssh", "SSH", "code", ""),
            ("scp", "SCP", "code", ""),
            ("sftp", "SFTP", "code", ""),
            ("tmux", "tmux", "code", ""),
            ("screen", "Screen", "code", ""),
            ("zellij", "Zellij", "code", ""),
            ("htop", "htop", "code", ""),
            ("btop", "btop", "code", ""),
            ("top", "top", "code", ""),
            ("watch", "watch", "code", ""),
            ("less", "less", "code", ""),
            ("man", "man", "code", ""),
            ("ranger", "Ranger", "code", ""),
            ("yazi", "Yazi", "code", ""),
            ("psql", "PostgreSQL", "code", ""),
            ("mysql", "MySQL", "code", ""),
            ("sqlite3", "SQLite", "code", ""),
            ("redis-cli", "Redis", "code", ""),
            ("mongosh", "MongoDB", "code", ""),
            ("mariadb", "MariaDB", "code", ""),
            ("duckdb", "DuckDB", "code", ""),
            ("docker", "Docker", "code", ""),
            ("podman", "Podman", "code", ""),
            ("kubectl", "Kubernetes", "code", ""),
            ("helm", "Helm", "code", ""),
            ("k9s", "K9s", "code", ""),
            ("terraform", "Terraform", "code", ""),
            ("tofu", "OpenTofu", "code", ""),
            ("ansible", "Ansible", "code", ""),
            ("aws", "AWS", "code", ""),
            ("gcloud", "Google Cloud", "code", ""),
            ("az", "Azure", "code", ""),
            ("fly", "Fly.io", "code", ""),
            ("vercel", "Vercel", "code", ""),
            ("minikube", "Minikube", "code", ""),
            ("kind", "kind", "code", ""),
            ("vagrant", "Vagrant", "code", ""),
            ("pytest", "pytest", "code", ""),
            ("jest", "Jest", "code", ""),
            ("eslint", "ESLint", "code", ""),
            ("prettier", "Prettier", "code", ""),
            ("tsc", "TypeScript", "code", ""),
            ("webpack", "Webpack", "code", ""),
            ("next", "Next.js", "code", ""),
            ("rails", "Rails", "code", ""),
            ("flask", "Flask", "code", ""),
            ("django", "Django", "code", ""),
            ("ruff", "Ruff", "code", ""),
            ("gcc", "GCC", "code", ""),
            ("clang", "Clang", "code", ""),
            ("gdb", "GDB", "code", ""),
            ("lldb", "LLDB", "code", ""),
            ("aider", "Aider", "code", "aider"),
            ("goose", "Goose", "code", "goose"),
            ("copilot", "Copilot", "code", "copilot"),
        ] {
            let entry = settings.programs.entry(id.into()).or_default();
            entry.name.get_or_insert_with(|| label.into());
            entry.icon.get_or_insert_with(|| icon.into());
            if !command.is_empty() {
                entry
                    .run
                    .get_or_insert_with(|| command.split_whitespace().map(String::from).collect());
            }
        }
        let mut aliases = BTreeMap::new();
        for (id, entry) in &mut settings.programs {
            ensure!(
                !id.trim().is_empty() && !id.contains(['/', '\\', '\0']),
                "Invalid program key"
            );
            for color in entry.color.iter().chain(&entry.tile) {
                ensure!(
                    matches!(color.len(), 7 | 9)
                        && color.starts_with('#')
                        && color[1..].bytes().all(|b| b.is_ascii_hexdigit()),
                    "Invalid color for {id}"
                );
            }
            for alias in &entry.r#match {
                ensure!(
                    !alias.is_empty() && aliases.insert(alias.clone(), id.clone()).is_none(),
                    "Invalid or duplicate alias {alias}"
                );
            }
            if let Some(run) = &mut entry.run {
                ensure!(
                    !run.is_empty()
                        && !run[0].trim().is_empty()
                        && !run[0].starts_with('-')
                        && run.iter().all(|arg| !arg.contains('\0')),
                    "Invalid run for {id}"
                );
                if basename(&run[0]) == "codex" && !run.iter().any(|arg| arg == "--no-daemon") {
                    run.insert(1, "--no-daemon".into());
                }
                ensure!(run.len() <= 256, "Too many arguments for {id}");
            }
        }
        for (alias, id) in [
            ("agent", "cursor"),
            ("kiro-cli", "kiro"),
            ("python3", "python"),
            ("pip3", "pip"),
            ("helix", "hx"),
        ] {
            aliases.entry(alias.into()).or_insert_with(|| id.into());
        }
        Ok(Self { settings, aliases })
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.settings.programs.len()
    }

    pub(super) fn load_images(
        &mut self,
        mut read: impl FnMut(&str) -> std::io::Result<Value>,
    ) -> Result<()> {
        for entry in self.settings.programs.values_mut() {
            if let Some(path) = &entry.icon
                && (path.contains('/') || path.contains('.'))
            {
                entry.image = Some(read(path)?);
            }
        }
        Ok(())
    }

    pub(super) fn icons(&self) -> impl Iterator<Item = &str> {
        self.settings
            .programs
            .values()
            .filter(|entry| entry.image.is_none())
            .filter_map(|entry| entry.icon.as_deref())
    }

    fn key<'a>(&'a self, name: &'a str) -> &'a str {
        if name != "agent" && self.settings.programs.contains_key(name) {
            return name;
        }
        if let Some(alias) = self.aliases.get(name) {
            return alias;
        }
        if self.settings.shells.contains(name) {
            "shell"
        } else {
            name
        }
    }

    pub(super) fn process(&self, argv: &[String]) -> Option<String> {
        let name = basename(argv.first()?);
        if self.settings.interpreters.contains(name) {
            for arg in &argv[1..] {
                if matches!(arg.as_str(), "-c" | "-e" | "--eval") {
                    break;
                }
                if arg.starts_with('-') || arg == "run" {
                    continue;
                }
                let file = basename(arg);
                let stem = match file.rsplit_once('.') {
                    Some((stem, "js" | "mjs" | "cjs" | "ts" | "py" | "rb" | "pl")) => stem,
                    _ => file,
                };
                if stem == "index" {
                    let mut path = arg.rsplit(['/', '\\']);
                    if let Some(package) = path.nth(2).filter(|p| !p.is_empty()) {
                        return Some(package.trim_end_matches("-cli").to_owned());
                    }
                }
                if !stem.is_empty() {
                    return Some(stem.to_owned());
                }
            }
        }
        (!name.is_empty()).then(|| name.to_owned())
    }

    pub(super) fn identity(
        &self,
        report: Option<&str>,
        process: Option<&str>,
        startup: Option<&str>,
    ) -> Value {
        let name = report
            .filter(|s| !s.is_empty())
            .or(process)
            .or(startup)
            .unwrap_or("shell");
        let key = self.key(name);
        let known = self.settings.programs.get(key);
        let entry = known.unwrap_or(&self.settings.programs["program"]);
        let hash = key
            .bytes()
            .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
        let mut identity = json!({
            "id": if known.is_some() { key } else { "program" },
            "name": if known.is_some() { entry.name.as_deref().unwrap_or(key) } else { key },
            "icon":entry.icon.as_deref().unwrap_or("terminal"),
            "tint":entry.tint.unwrap_or(true),
            "tile":entry.tile.clone().unwrap_or_else(||format!("#{:06x}",(hash & 0x7f7f7f) | 0x303030)),
            "color":entry.color.as_deref().unwrap_or("#ffffff"),
        });
        if let Some(image) = &entry.image {
            identity["image"] = image.clone();
        }
        identity
    }

    pub(super) fn known_agents(
        &self,
        installed: Option<&[bool]>,
        picks: Option<&std::collections::HashMap<String, u64>>,
    ) -> Vec<Value> {
        // Keep each result paired with the original probe slot before ranking.
        let mut agents = self.launchers().enumerate().collect::<Vec<_>>();
        if let Some(picks) = picks {
            agents.sort_by_key(|(_, (id, _))| {
                std::cmp::Reverse(picks.get(*id).copied().unwrap_or_default())
            });
        }
        agents
            .into_iter()
            .map(|(index, (id, run))| {
                json!({
                    "id":id, "program":self.identity(Some(id),None,None),
                    "run":run,"installed":installed.and_then(|bits|bits.get(index))
                })
            })
            .collect()
    }

    pub(super) fn launchers(&self) -> impl Iterator<Item = (&str, &[String])> {
        self.settings
            .programs
            .iter()
            .filter_map(|(id, e)| Some((id.as_str(), e.run.as_deref()?)))
    }
}
