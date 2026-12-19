use super::super::runtime::{Mode, Node, Script, Sources};
use super::*;
use fs::Fs as _;
use futures::StreamExt as _;
use serde_json::json;
use std::path::Path;

fn local_set(key: &str, value: &str) -> Write {
    Write::LocalSet {
        key: key.into(),
        value: value.into(),
    }
}

#[test]
fn canonical_props_partition_local_state_and_target_invalidation() -> Result<()> {
    let first = LocalKey::new(
        "notes",
        &json!({"values": [{"b": 1, "a": 2}], "count": -0.0}),
    )?;
    let equivalent = LocalKey::new(
        "notes",
        &json!({"count": 0, "values": [{"a": 2, "b": 1.0}]}),
    )?;
    let different_props = LocalKey::new("notes", &json!({"count": 1}))?;
    let different_mod = LocalKey::new(
        "calendar",
        &json!({"count": 0, "values": [{"a": 2, "b": 1}]}),
    )?;
    let null = LocalKey::new("notes", &Value::Null)?;
    assert_eq!(first, equivalent);
    assert_ne!(null, LocalKey::new("notes", &json!({}))?);

    let mut txn = Transaction::default();
    txn.apply(&first, false, vec![local_set("text", "saved")])?;
    let subscribed: Topics = serde_json::from_value(json!(["local_storage"]))?;
    let unrelated: Topics = serde_json::from_value(json!(["visibility"]))?;
    let mut snapshot = json!({});
    txn.snapshot(&equivalent, false, &mut snapshot);
    assert_eq!(snapshot["localStorage"], json!({"text": "saved"}));
    assert!(txn.invalidation.affects(&equivalent, &subscribed, false));
    assert!(!txn.invalidation.affects(&equivalent, &unrelated, false));
    for key in [different_props, different_mod, null] {
        txn.snapshot(&key, false, &mut snapshot);
        assert_eq!(snapshot["localStorage"], json!({}));
        assert!(!txn.invalidation.affects(&key, &subscribed, false));
    }
    Ok(())
}

#[test]
fn permission_failure_and_quota_failure_are_transactional() -> Result<()> {
    let key = LocalKey::new("notes", &Value::Null)?;
    let mut txn = Transaction::default();
    let shared = || Write::SharedSet {
        key: "counter".into(),
        value: json!(42),
    };
    assert!(
        txn.apply(
            &key,
            false,
            vec![local_set("text", "must not leak"), shared()]
        )
        .is_err()
    );
    assert!(
        txn.apply(
            &key,
            true,
            vec![shared(), local_set("too big", &"x".repeat(MAX_VALUE + 1))],
        )
        .is_err()
    );
    let mut snapshot = json!({});
    txn.snapshot(&key, true, &mut snapshot);
    assert_eq!(snapshot, json!({"localStorage": {}, "shared": {}}));

    txn.apply(&key, true, vec![shared()])?;
    let other = LocalKey::new("calendar", &Value::Null)?;
    let shared_reader: Topics = serde_json::from_value(json!(["shared"]))?;
    assert!(txn.invalidation.affects(&other, &shared_reader, true));
    assert!(!txn.invalidation.affects(&other, &shared_reader, false));
    txn.snapshot(&other, true, &mut snapshot);
    assert_eq!(snapshot["shared"], json!({"counter": 42}));
    Ok(())
}

#[test]
fn bridge_exposes_fresh_props_and_reads_its_draft_without_committing_check_mode() -> Result<()> {
    let source = Arc::new(Sources::single(
        r#"
        import { props, localStorage, shared, setShared } from "jeg";
        export default class {
          init(value, cx) {
            if (!cx.checking || shared("number") !== null) throw new Error("probe must start empty");
            props().nested.number = 99;
            localStorage.setItem("__proto__", value.nested.number);
            setShared("number", props().nested.number);
          }
          render(cx) {
            cx.subscribe("visibility");
            return localStorage.getItem("__proto__") + ":" + shared("number");
          }
        }
    "#,
    ));
    let props = json!({"nested": {"number": 7}});
    let key = LocalKey::new("notes", &props)?;
    let persistent = Transaction::default();
    let mut probe = Transaction::default();
    let mut snapshot = json!({});
    probe.snapshot(&key, true, &mut snapshot);
    let snapshot = snapshot.to_string();
    let script = Script::new(source, &props, &snapshot, Mode::Check)?;
    assert!(matches!(script.render(&snapshot)?, Node::Text(text) if text == "7:7"));
    let pending = script.pending()?;
    assert!(pending.topics.contains(Topic::Visibility));
    assert!(pending.topics.contains(Topic::LocalStorage));
    assert!(pending.topics.contains(Topic::Shared));
    assert!(pending.jobs.is_empty());
    probe.apply(&key, true, pending.writes)?;
    let mut snapshot = json!({});
    persistent.snapshot(&key, true, &mut snapshot);
    assert_eq!(snapshot, json!({"localStorage": {}, "shared": {}}));
    Ok(())
}

#[gpui::test]
async fn persistence_keeps_corrupt_data_and_writes_the_latest_accepted_snapshot(
    cx: &mut gpui::TestAppContext,
) {
    let fs = fs::FakeFs::new(cx.executor());
    let profile = Path::new("/profile");
    let path = profile.join("ui-mod-state.json");
    fs.insert_tree(profile, json!({"ui-mod-state.json": "incomplete JSON"}))
        .await;
    let data = persist::load(fs.clone(), path.clone()).await.unwrap();
    assert!(data.local.is_empty());
    assert!(data.shared.is_empty());
    let names: Vec<_> = fs
        .read_dir(profile)
        .await
        .unwrap()
        .collect::<Vec<_>>()
        .await;
    let backup = names
        .into_iter()
        .map(Result::unwrap)
        .find(|path| path.to_string_lossy().contains(".corrupt-"))
        .unwrap();
    assert_eq!(fs.load(&backup).await.unwrap(), "incomplete JSON");

    let (mut writer, _worker) =
        cx.update(|cx| persist::Writer::start(fs.clone(), path.clone(), cx));
    let key = LocalKey::new("notes", &Value::Null).unwrap();
    let mut txn = Transaction::default();
    for value in ["first", "second", "latest"] {
        txn.apply(&key, false, vec![local_set("text", value)])
            .unwrap();
        writer.save(txn.data.clone());
        cx.run_until_parked();
    }
    writer.flush().await.unwrap();
    let restored = persist::load(fs.clone(), path.clone()).await.unwrap();
    let mut snapshot = json!({});
    restored.snapshot(&key, false, &mut snapshot);
    assert_eq!(snapshot["localStorage"], json!({"text": "latest"}));

    let other = persist::load(fs, Path::new("/different-profile/state.json").into())
        .await
        .unwrap();
    other.snapshot(&key, false, &mut snapshot);
    assert_eq!(snapshot["localStorage"], json!({}));
}
