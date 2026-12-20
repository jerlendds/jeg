use super::super::catalog::read_file;
use super::{DRIVER, Vm};
use anyhow::{Result, ensure};
use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::{CatchResultExt, Ctx, Error, Module};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

const ENTRY: &str = "local/main.js";
const MAX_MODULES: usize = 32;
const MAX_IMPORTS: usize = 128;
const MAX_MODULE_BYTES: u64 = 128 * 1024;
const MAX_GRAPH_BYTES: u64 = 512 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct Sources(BTreeMap<String, Arc<str>>);

impl Sources {
    pub fn load_link(&mut self, root: &Path) -> Result<()> {
        let code = read_file(&root.join("link.js"), MAX_MODULE_BYTES as u64)?;
        super::link(&code, None)?;
        self.0.insert("@jeg/link".into(), code.into());
        Ok(())
    }

    pub fn link(&self) -> Option<&str> {
        self.0.get("@jeg/link").map(AsRef::as_ref)
    }

    pub fn single(source: &str) -> Self {
        Self(BTreeMap::from([(ENTRY.into(), source.into())]))
    }

    pub fn read(root: &Path) -> Result<Self> {
        let root = root.canonicalize()?;
        let graph = Arc::new(Mutex::new(DiskGraph {
            root,
            files: BTreeMap::new(),
            bytes: 0,
        }));
        let vm = Vm::new()?;
        vm.runtime
            .set_loader(ModResolver::default(), ModLoader::Disk(graph.clone()));
        // QuickJS resolves the entire static import graph during declaration.
        // Collect it off the UI thread without executing any module code.
        vm.context.with(|cx| {
            Module::declare(cx.clone(), DRIVER, include_str!("../api/driver.js"))
                .map(|_| ())
                .catch(&cx)
                .map_err(|error| anyhow::anyhow!("{error}"))
        })?;
        let mut graph = graph.lock().expect("mod graph lock poisoned");
        Ok(Self(std::mem::take(&mut graph.files)))
    }
}

#[derive(Default)]
pub(super) struct ModResolver {
    sealed: Arc<AtomicBool>,
    imports: usize,
}

impl ModResolver {
    pub(super) fn seal_flag(&self) -> Arc<AtomicBool> {
        self.sealed.clone()
    }
}

impl Resolver for ModResolver {
    fn resolve<'js>(
        &mut self,
        _: &Ctx<'js>,
        base: &str,
        name: &str,
        attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        let denied = || Error::new_resolving(base, name);
        if attributes.is_some() || self.sealed.load(Ordering::Relaxed) {
            return Err(denied());
        }
        self.imports += 1;
        if self.imports > MAX_IMPORTS {
            return Err(Error::new_resolving_message(
                base,
                name,
                "mod import graph has too many imports",
            ));
        }
        match name {
            "gpui-kit" | "gpui-base" | "jeg" => Ok(name.into()),
            "@jeg/queue" if matches!(base, DRIVER | "jeg" | "@jeg/scope") => Ok(name.into()),
            "@jeg/host" if matches!(base, DRIVER | "jeg" | "@jeg/scope" | "gpui-kit") => Ok(name.into()),
            "@jeg/elements" if matches!(base, DRIVER | "gpui-kit") => Ok(name.into()),
            "@jeg/scope" if matches!(base, DRIVER | "jeg") => Ok(name.into()),
            "@jeg/controls" if matches!(base, DRIVER | "gpui-kit") => Ok(name.into()),
            "@jeg/state" if base == "@jeg/host" => Ok(name.into()),
            "@jeg/main" if base == DRIVER => Ok(ENTRY.into()),
            name if base.starts_with("local/") => relative(base, name).ok_or_else(denied),
            _ => Err(denied()),
        }
    }
}

fn relative(base: &str, name: &str) -> Option<String> {
    if !(name.starts_with("./") || name.starts_with("../"))
        || !name.ends_with(".js")
        || name.len() > 512
        || name.contains(['\\', ':', '\0'])
    {
        return None;
    }
    let (dir, _) = base.rsplit_once('/')?;
    let mut parts: Vec<_> = dir.split('/').collect();
    for part in name.split('/') {
        match part {
            "." => {}
            ".." if parts.len() > 1 => {
                parts.pop();
            }
            ".." | "" => return None,
            part if part.ends_with(['.', ' ']) => return None,
            part => parts.push(part),
        }
    }
    let path = parts.join("/");
    (path.len() <= 512).then_some(path)
}

pub(super) struct DiskGraph {
    root: PathBuf,
    files: BTreeMap<String, Arc<str>>,
    bytes: u64,
}

impl DiskGraph {
    fn read(&mut self, name: &str) -> Result<Arc<str>> {
        if let Some(source) = self.files.get(name) {
            return Ok(source.clone());
        }
        ensure!(
            self.files.len() < MAX_MODULES,
            "at most {MAX_MODULES} local modules are allowed"
        );
        let relative = name.strip_prefix("local/").expect("must be a local module");
        let path = self.root.join(relative);
        let canonical = path.canonicalize()?;
        ensure!(
            canonical.starts_with(&self.root),
            "module escapes the mod root"
        );
        // Reject aliases as well as escapes (including symlinked parent directories).
        // This gives each file one module identity and matches the source watcher.
        ensure!(
            canonical == path,
            "module path must not contain symlinks or aliases"
        );
        let source: Arc<str> = read_file(&path, MAX_MODULE_BYTES)?.into();
        self.bytes += source.len() as u64;
        ensure!(
            self.bytes <= MAX_GRAPH_BYTES,
            "mod import graph is too large"
        );
        self.files.insert(name.to_owned(), source.clone());
        Ok(source)
    }
}

pub(super) enum ModLoader {
    Disk(Arc<Mutex<DiskGraph>>),
    Snapshot(Arc<Sources>),
}

impl Loader for ModLoader {
    fn load<'js>(
        &mut self,
        cx: &Ctx<'js>,
        name: &str,
        _: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js>> {
        let source = match name {
            "gpui-kit" => include_str!("../api/gpui-kit.js"),
            "gpui-base" => "export { v_flex, ScrollHandle } from 'gpui-kit';",
            "jeg" => include_str!("../api/jeg.js"),
            "@jeg/queue" => include_str!("../keymap/queue.js"),
            "@jeg/host" => include_str!("../api/host.js"),
            "@jeg/elements" => include_str!("../elements/builders.js"),
            "@jeg/scope" => include_str!("scope.js"),
            "@jeg/controls" => include_str!("../controls/controls.js"),
            "@jeg/state" => include_str!("../state/bridge.js"),
            name if name.starts_with("local/") => {
                let source = match self {
                    Self::Disk(graph) => graph
                        .lock()
                        .expect("mod graph lock poisoned")
                        .read(name)
                        .map_err(|error| Error::new_loading_message(name, format!("{error:#}")))?,
                    Self::Snapshot(sources) => sources
                        .0
                        .get(name)
                        .cloned()
                        .ok_or_else(|| Error::new_loading(name))?,
                };
                return Module::declare(cx.clone(), name, source.as_bytes());
            }
            _ => return Err(Error::new_loading(name)),
        };
        Module::declare(cx.clone(), name, source)
    }
}
