use super::Data;
use anyhow::{Context as _, Result, ensure};
use fs::{Fs, RenameOptions};
use futures::{
    FutureExt as _, StreamExt as _,
    channel::{mpsc, oneshot},
    select_biased,
};
use gpui::{App, AppContext as _, Task};
use parking_lot::Mutex;
use std::{
    io::Read as _,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

// 128 buckets bounded to 24 KiB, plus their escaped 16 KiB serialized props.
const MAX_FILE: usize = 8 * 1024 * 1024;

pub(super) async fn load(fs: Arc<dyn Fs>, path: PathBuf) -> Result<Data> {
    let Some(metadata) = fs.metadata(&path).await? else {
        return Ok(Data::default());
    };
    ensure!(
        !metadata.is_dir && !metadata.is_symlink && !metadata.is_fifo,
        "State file must be a regular file"
    );
    let result = if metadata.len > MAX_FILE as u64 {
        Err(anyhow::anyhow!("State file is too large"))
    } else {
        let mut bytes = Vec::new();
        fs.open_sync(&path)
            .await?
            .take((MAX_FILE + 1) as u64)
            .read_to_end(&mut bytes)?;
        decode(&bytes)
    };
    match result {
        Ok(data) => Ok(data),
        Err(error) => {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let backup = path.with_extension(format!("json.corrupt-{stamp}"));
            fs.rename(&path, &backup, RenameOptions::default())
                .await
                .with_context(|| format!("preserving invalid state ({error:#})"))?;
            log::warn!(
                "Invalid UI mod state ({error:#}); backed up to {}",
                backup.display()
            );
            Ok(Data::default())
        }
    }
}

fn decode(bytes: &[u8]) -> Result<Data> {
    ensure!(bytes.len() <= MAX_FILE, "State file is too large");
    let data: Data = serde_json::from_slice(bytes)?;
    data.validate()?;
    Ok(data)
}

#[derive(Default)]
struct Mailbox {
    next: Option<Data>,
    quit: Option<oneshot::Sender<()>>,
}

pub(super) struct Writer {
    mailbox: Arc<Mutex<Mailbox>>,
    wake: mpsc::Sender<()>,
}

impl Writer {
    pub(super) fn start(fs: Arc<dyn Fs>, path: PathBuf, cx: &App) -> (Self, Task<()>) {
        let (wake, rx) = mpsc::channel(1);
        let mailbox = Arc::new(Mutex::new(Mailbox::default()));
        let writer = Self {
            mailbox: mailbox.clone(),
            wake,
        };
        let executor = cx.background_executor().clone();
        let worker = cx.background_spawn(run(fs, path, mailbox, rx, executor));
        (writer, worker)
    }

    pub(super) fn save(&mut self, data: Data) {
        self.mailbox.lock().next = Some(data);
        // Only the latest accepted snapshot is needed; a queued wake is enough.
        let _ = self.wake.try_send(());
    }

    pub(super) fn flush(&mut self) -> oneshot::Receiver<()> {
        let (sender, receiver) = oneshot::channel();
        self.mailbox.lock().quit = Some(sender);
        let _ = self.wake.try_send(());
        receiver
    }
}

async fn run(
    fs: Arc<dyn Fs>,
    path: PathBuf,
    mailbox: Arc<Mutex<Mailbox>>,
    mut wakes: mpsc::Receiver<()>,
    executor: gpui::BackgroundExecutor,
) {
    let mut retry = None;
    loop {
        let wake = if let Some(mut timer) = retry.take() {
            select_biased! {
                wake = wakes.next().fuse() => wake,
                () = timer => Some(()),
            }
        } else {
            wakes.next().await
        };
        if wake.is_none() {
            return;
        }
        let Mailbox { next, quit } = std::mem::take(&mut *mailbox.lock());
        if let Some(data) = next {
            if let Err(error) = save(fs.as_ref(), &path, &data).await {
                log::error!("Could not persist UI mod state: {error:#}");
                if quit.is_none() {
                    mailbox.lock().next.get_or_insert(data);
                    retry = Some(executor.timer(Duration::from_secs(1)).fuse());
                }
            }
        }
        if let Some(quit) = quit {
            let _ = quit.send(());
            return;
        }
    }
}

async fn save(fs: &dyn Fs, path: &Path, data: &Data) -> Result<()> {
    let text = serde_json::to_string(data)?;
    ensure!(text.len() <= MAX_FILE, "State file is too large");
    fs.create_dir(path.parent().context("State path has no parent")?)
        .await?;
    fs.atomic_write(path.to_path_buf(), text).await
}
