//! Fetch only a selected public tree. Blob IDs keep all reads on one snapshot.
use super::*;
use std::{
    io::Read,
    process::{Command, Stdio},
};

pub(super) fn get(endpoint: &str, limit: usize) -> Result<Vec<u8>> {
    let mut child = Command::new("curl")
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--max-time",
            "30",
            "--header",
            "Accept: application/vnd.github.raw+json",
        ])
        .arg(format!("https://api.github.com/repos/{endpoint}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .context("GitHub import requires curl")?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes);
    let status = child.wait()?;
    read?;
    ensure!(bytes.len() <= limit, "GitHub response too large");
    ensure!(status.success(), "GitHub download failed");
    Ok(bytes)
}

#[derive(Deserialize)]
struct Tree {
    truncated: bool,
    tree: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    path: String,
    mode: String,
    sha: String,
    size: Option<usize>,
}

pub(super) fn load(
    url: &str,
    mut fetch: impl FnMut(&str, usize) -> Result<Vec<u8>>,
) -> Result<Files> {
    let parts: Vec<_> = url
        .strip_prefix("https://github.com/")
        .context("expected GitHub URL")?
        .trim_end_matches('/')
        .split('/')
        .collect();
    for part in &parts {
        archive::component(part)?;
    }
    let (owner, repo, revision, folder) = match parts.as_slice() {
        [owner, repo] => (*owner, *repo, "HEAD", &[][..]),
        [owner, repo, "tree", revision, folder @ ..] => (*owner, *repo, *revision, folder),
        _ => bail!("expected GitHub repository or tree URL"),
    };
    let base = format!("{owner}/{repo}/git");
    let tree: Tree = serde_json::from_slice(&fetch(
        &format!("{base}/trees/{revision}?recursive=1"),
        archive::LIMIT,
    )?)?;
    ensure!(!tree.truncated, "incomplete GitHub tree");
    let prefix = folder.iter().map(|p| format!("{p}/")).collect::<String>();
    let mut files = Files::new();
    let mut budget = archive::LIMIT;
    for entry in tree.tree {
        let Some(path) = entry.path.strip_prefix(&prefix) else {
            continue;
        };
        if entry.mode == "040000" {
            continue;
        }
        ensure!(
            matches!(entry.mode.as_str(), "100644" | "100755"),
            "expected regular file"
        );
        ensure!(
            entry.sha.len() == 40 && entry.sha.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid blob ID"
        );
        let size = entry.size.context("missing blob size")?;
        budget = budget.checked_sub(size).context("package too large")?;
        ensure!(
            files.len() < 512 && !files.contains_key(path),
            "duplicate or excessive entries"
        );
        let data = fetch(&format!("{base}/blobs/{}", entry.sha), size)?;
        ensure!(data.len() == size, "incomplete blob");
        files.insert(path.to_owned(), data);
    }
    let mut files = archive::validate(files)?;
    if !files.contains_key("package.json") {
        normalize(&mut files, folder.last().copied().unwrap_or(repo))?;
    }
    Ok(files)
}
