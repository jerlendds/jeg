pub(super) fn single(mut ids: impl Iterator<Item = String>) -> Result<String, &'static str> {
    let first = ids
        .next()
        .ok_or("no workspace available, open a project and run jeg app list")?;
    if ids.next().is_some() {
        return Err("ambiguous window, run jeg app list and pass --window ID");
    }
    Ok(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn implicit_target_requires_one_workspace() {
        assert!(
            single(std::iter::empty())
                .unwrap_err()
                .contains("open a project")
        );
        assert_eq!(single(["7".into()].into_iter()).unwrap(), "7");
        let error = single(["7".into(), "9".into()].into_iter()).unwrap_err();
        assert!(error.contains("jeg app list") && error.contains("--window ID"));
    }
}
