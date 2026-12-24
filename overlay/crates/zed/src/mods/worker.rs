//! A QuickJS context is thread-affine. Only owned inputs and validated output
//! cross this boundary. The foreground drives one turn at a time so that the
//! next snapshot includes all writes committed by its predecessor.
use super::*;
use futures::channel::oneshot;
use std::{collections::VecDeque, sync::mpsc, thread};

pub(super) type Prepared = (Worker, Arc<Node>, Pending);
type Done = oneshot::Sender<Result<Reply>>;
type OnDrag = Box<dyn FnOnce(&mut App)>;

pub(super) enum Turn {
    Render(String),
    Event(Option<usize>, Value),
    Key(String),
    Fire(u32, Option<Value>),
    Complete(u32, Value),
    Enqueue(String),
    StartDrag(Option<usize>),
    Drag(Point<Pixels>, Point<Pixels>),
}

// GPUI's deterministic test scheduler rejects wakeups from OS threads.
// In test builds give the receiver a local parker instead of GPUI's waker.
// Both paths run exactly the same worker and exchange the same messages.
async fn response<T>(receiver: oneshot::Receiver<T>) -> Result<T, oneshot::Canceled> {
    #[cfg(test)]
    {
        smol::block_on(receiver)
    }
    #[cfg(not(test))]
    {
        receiver.await
    }
}

enum Message {
    Run(Turn, String, bool, Done),
    Close(Arc<Definition>, oneshot::Sender<Result<()>>),
}

#[derive(Default)]
struct Reply {
    frame: Option<(Arc<Node>, String)>,
    pending: Option<Pending>,
    requests: Vec<Request>,
    accepted: bool,
    dirty: bool,
}

impl Turn {
    fn run(self, script: &Script, snapshot: &str, previous: bool) -> Result<Reply> {
        let mut reply = Reply::default();
        match self {
            Self::Render(metrics) => {
                let tree = script.render_with_metrics(snapshot, &metrics)?;
                reply.frame = Some((Arc::new(tree), metrics));
            }
            Self::Event(index, payload) => {
                reply.requests = script.frame_event(index, snapshot, &payload, previous)?;
            }
            Self::Key(key) => reply.requests = script.key(&key, snapshot)?.unwrap_or_default(),
            Self::Fire(id, result) => {
                let context;
                let mut input = snapshot;
                if let Some(result) = result {
                    let mut data: Value = serde_json::from_str(snapshot)?;
                    data["effectResult"] = result;
                    context = data.to_string();
                    input = &context;
                }
                reply.requests = script.fire(id, input)?;
            }
            Self::Complete(ticket, response) => {
                script.complete(ticket, &response)?;
                reply.dirty = true;
            }
            Self::Enqueue(payload) => {
                reply.requests = script.enqueue(&payload, snapshot)?;
                reply.dirty = true;
            }
            Self::StartDrag(index) => {
                script.frame_start_drag(index, previous)?;
                return Ok(reply);
            }
            Self::Drag(position, delta) => {
                reply.accepted = script.drag(position, delta, snapshot)?
            }
        }
        reply.pending = Some(script.pending()?);
        Ok(reply)
    }
}

pub(super) struct Worker {
    sender: mpsc::SyncSender<Message>,
    pub(super) titlebar_drag: bool,
    pub(super) handles_keys: bool,
    busy: bool,
    scheduled: bool,
    queue: VecDeque<(u64, Turn, Option<OnDrag>)>,
}

impl Worker {
    pub(super) async fn start(
        source: Arc<runtime::Sources>,
        props: Value,
        snapshot: String,
        mode: Mode,
    ) -> Result<Prepared> {
        let (sender, inbox) = mpsc::sync_channel(2);
        let (ready, receive) = oneshot::channel();
        thread::Builder::new()
            .name("jeg-mod".into())
            .stack_size(4 * 1024 * 1024)
            .spawn(move || {
                let init = || -> Result<_> {
                    let script = Script::new(source, &props, &snapshot, mode)
                        .context("Mod initialization failed")?;
                    let tree = script
                        .render(&snapshot)
                        .context("Initial mod render failed")?;
                    let pending = script.pending()?;
                    Ok((script, Arc::new(tree), pending))
                };
                let (script, tree, pending) = match init() {
                    Ok(value) => value,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return;
                    }
                };
                if ready
                    .send(Ok((
                        script.titlebar_drag,
                        script.handles_keys,
                        tree,
                        pending,
                    )))
                    .is_err()
                {
                    return;
                }
                while let Ok(message) = inbox.recv() {
                    match message {
                        Message::Run(turn, snapshot, previous, done) => {
                            let result = turn.run(&script, &snapshot, previous);
                            let failed = result.is_err();
                            if done.send(result).is_err() || failed {
                                break;
                            }
                        }
                        Message::Close(definition, done) => {
                            let result = futures::executor::block_on(script.finish(
                                std::time::Instant::now,
                                |delay| async move { thread::sleep(delay) },
                                || definition.still_authorized(paths::config_dir()),
                            ));
                            let _ = done.send(result);
                            break;
                        }
                    }
                }
            })?;
        let (titlebar_drag, handles_keys, tree, pending) = response(receive)
            .await
            .context("Mod worker stopped during initialization")??;
        Ok((
            Self {
                sender,
                titlebar_drag,
                handles_keys,
                busy: false,
                scheduled: false,
                queue: VecDeque::new(),
            },
            tree,
            pending,
        ))
    }

    pub(super) async fn close(self, definition: Arc<Definition>) -> Result<()> {
        let (done, receive) = oneshot::channel();
        self.sender
            .try_send(Message::Close(definition, done))
            .map_err(|_| anyhow::anyhow!("Mod worker unavailable"))?;
        response(receive).await?
    }
}

// A selection drag emits a complete control snapshot at pointer frequency.
// Only replace adjacent snapshots with identical text. Edits stay ordered.
fn replaces_event(previous: &Value, next: &Value) -> bool {
    (previous["type"] == "mouse_move" && next["type"] == "mouse_move")
        || (previous.get("selection").is_some()
            && next.get("selection").is_some()
            && previous["value"].is_string()
            && previous["value"] == next["value"])
}

impl ModView {
    pub(super) fn submit(&mut self, turn: Turn, cx: &mut Context<Self>) {
        self.submit_with_drag(turn, None, cx);
    }

    pub(super) fn submit_with_drag(
        &mut self,
        turn: Turn,
        on_drag: Option<OnDrag>,
        cx: &mut Context<Self>,
    ) {
        let Some(worker) = self.script.as_mut() else {
            return;
        };
        let item = (self.snapshot_generation, turn, on_drag);
        let replace = match (worker.queue.back(), &item.1) {
            (Some((_, Turn::Enqueue(a), _)), Turn::Enqueue(b))
                if a == b && a.contains("\"editor.changed\"") =>
            {
                true
            }
            (Some((_, Turn::Drag(..), _)), Turn::Drag(..)) => true,
            (Some((frame, Turn::Event(a, previous), _)), Turn::Event(b, next)) => {
                *frame == item.0 && a == b && replaces_event(previous, next)
            }
            _ => false,
        };
        if replace {
            worker.queue.pop_back();
        }
        if worker.queue.len() >= 64 {
            self.fail(anyhow::anyhow!("Mod event queue overflow"), cx);
            return;
        }
        worker.queue.push_back(item);
        self.schedule(cx);
    }

    pub(super) fn schedule(&mut self, cx: &mut Context<Self>) {
        let Some(worker) = self.script.as_mut() else {
            return;
        };
        if worker.busy || worker.scheduled {
            return;
        }
        worker.scheduled = true;
        let generation = self.runtime_generation;
        let window = self.window;
        cx.spawn(async move |view, cx| {
            let _ = window.update(cx, |_, window, cx| {
                let _ = view.update(cx, |view, cx| {
                    if view.runtime_generation == generation
                        && let Some(worker) = &mut view.script
                    {
                        worker.scheduled = false;
                        view.pump(window, cx);
                    }
                });
            });
        })
        .detach();
    }

    fn pump(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(worker) = self.script.as_mut() else {
            return;
        };
        if worker.busy {
            return;
        }
        let (frame, turn, on_drag) = if let Some(item) = worker.queue.pop_front() {
            item
        } else if self.dirty {
            self.dirty = false;
            (
                self.snapshot_generation,
                Turn::Render(self.elements.metrics()),
                None,
            )
        } else {
            return;
        };
        if !self.authorized(cx) {
            return;
        }
        let sent_placement = self.placement.clone();
        let (snapshot, sent_host) = self.snapshot(self.is_visible(window, cx), window, cx);
        let (done, receive) = oneshot::channel();
        let worker = self.script.as_mut().unwrap();
        worker.busy = true;
        let message = Message::Run(turn, snapshot, frame != self.snapshot_generation, done);
        if worker.sender.try_send(message).is_err() {
            self.fail(anyhow::anyhow!("Mod worker unavailable"), cx);
            return;
        }
        let generation = self.runtime_generation;
        let owner = self.window;
        cx.spawn(async move |view, cx| {
            let result = response(receive)
                .await
                .context("Mod worker stopped")
                .and_then(|r| r);
            let _ = owner.update(cx, |_, window, cx| {
                let _ = view.update(cx, |view, cx| {
                    if view.runtime_generation != generation || !view.authorized(cx) {
                        return;
                    }
                    view.script.as_mut().unwrap().busy = false;
                    let result = result.and_then(|reply| {
                        let rendered = reply.frame.is_some();
                        if let Some((tree, metrics)) = reply.frame {
                            view.publish(tree, metrics, window, cx)?;
                        }
                        if let Some(pending) = reply.pending {
                            view.install_pending(pending, cx);
                        }
                        if view.script.is_none() {
                            return Ok(());
                        }
                        if rendered {
                            // Compare newly discovered subscriptions with the actual
                            // input, including changes made while the worker ran.
                            view.host_snapshots = sent_host;
                            let current = view
                                .host_data(Some(window), cx, |topic| view.topics.contains(topic));
                            view.dirty |= view.host_changed(&current)
                                || (view.topics.contains(Topic::Placement)
                                    && view.placement != sent_placement);
                            view.host_snapshots = current;
                            if view.watches_focus() {
                                view.observe_pane_focus(window, cx);
                            } else {
                                view.pane_focus_subscriptions.clear();
                                view.subscribed_panes.clear();
                            }
                        }
                        if reply.accepted
                            && let Some(apply) = on_drag
                        {
                            apply(cx);
                        }
                        view.dirty |= reply.dirty;
                        view.queue_requests(reply.requests, window, cx);
                        view.pump(window, cx);
                        Ok(())
                    });
                    if let Err(error) = result {
                        // Stop the failed VM and invalidate its listeners, but keep
                        // the last validated frame visible until reload. Revoked
                        // views take the authorization exit above and stay empty.
                        let last_frame = view.tree.take();
                        view.fail(error, cx);
                        view.tree = last_frame;
                    }
                });
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn run(worker: &Worker, turn: Turn, previous: bool) -> Result<Reply> {
        let (done, receive) = oneshot::channel();
        worker
            .sender
            .try_send(Message::Run(turn, "{}".into(), previous, done))
            .map_err(|_| anyhow::anyhow!("worker unavailable"))?;
        receive.await?
    }

    fn label(tree: &Node) -> &str {
        let Node::Element { children, .. } = tree else {
            panic!("missing button")
        };
        let Node::Text(text) = &children[0] else {
            panic!("missing label")
        };
        text
    }

    #[test]
    fn selection_drag_keeps_final_range_and_all_text_edits() {
        let mut pending = VecDeque::new();
        for (text, end) in
            (0..1000)
                .map(|i| ("cell", i % 5))
                .chain([("cell!", 5), ("cell!", 0), ("cell", 4)])
        {
            let next = json!({"value":text,"selection":{"start":0,"end":end}});
            if pending
                .back()
                .is_some_and(|last| replaces_event(last, &next))
            {
                pending.pop_back();
            }
            pending.push_back(next);
            assert!(pending.len() < 64);
        }
        assert_eq!(pending.len(), 3);
        assert_eq!(pending[0]["selection"]["end"], 4);
        assert_eq!(pending[1]["value"], "cell!");
        assert_eq!(pending[1]["selection"]["end"], 0);
        assert_eq!(pending[2]["value"], "cell");
        let click = json!({"type":"click"});
        assert!(!replaces_event(&click, &click));
        assert!(!replaces_event(&pending[0], &click));
    }

    #[test]
    fn command_wakes_only_the_waiting_copy_and_publishes_its_timer() -> Result<()> {
        futures::executor::block_on(async {
            let source = Arc::new(runtime::Sources::single(
                r#"export default class {
                    init(_, cx) {
                        cx.spawn(async task => {
                            const message = await task.nextCommand();
                            await task.sleep(20);
                            this.label = message.command;
                            task.notify();
                        });
                    }
                    render() { return this.label ?? "waiting"; }
                }"#,
            ));
            let start = || Worker::start(source.clone(), Value::Null, "{}".into(), Mode::Live);
            let (first, _, pending) = start().await?;
            assert!(pending.jobs.is_empty());
            let command = Turn::Enqueue(json!({"command": "jump", "args": null}).to_string());
            let pending = run(&first, command, false).await?.pending.unwrap();
            assert_eq!(pending.jobs.len(), 1);
            let timer = Turn::Fire(pending.jobs[0].id, None);
            let pending = run(&first, timer, false).await?.pending.unwrap();
            assert!(pending.dirty && pending.jobs.is_empty());
            let render = Turn::Render("{}".into());
            let tree = run(&first, render, false).await?.frame.unwrap().0;
            assert!(matches!(&*tree, Node::Text(text) if text == "jump"));
            let (_, tree, pending) = start().await?;
            assert!(matches!(&*tree, Node::Text(text) if text == "waiting"));
            assert!(pending.jobs.is_empty());
            Ok(())
        })
    }

    #[test]
    fn independent_workers_keep_displayed_callbacks_and_immutable_frames() -> Result<()> {
        futures::executor::block_on(async {
            let source = Arc::new(runtime::Sources::single(
                r#"
                import { div } from "gpui-kit";
                export default class {
                    frame = 0;
                    selected = 0;
                    render() {
                        const frame = ++this.frame;
                        return div().id("pick").child(frame + "/" + this.selected)
                          .on_click((_, cx) => { this.selected = frame; cx.notify(); });
                    }
                }"#,
            ));
            let start = || Worker::start(source.clone(), Value::Null, "{}".into(), Mode::Live);
            let (first, second) = futures::join!(start(), start());
            let (first, original, _) = first?;
            let (second, _, _) = second?;
            let render = || Turn::Render("{}".into());
            let next = run(&first, render(), false).await?.frame.unwrap().0;
            assert_eq!(label(&next), "2/0");
            let event = Turn::Event(Some(0), json!({"type": "click"}));
            assert!(run(&first, event, true).await?.pending.unwrap().dirty);
            let updated = run(&first, render(), false).await?.frame.unwrap().0;
            assert_eq!(label(&updated), "3/1");
            assert_eq!(label(&original), "1/0");
            let other = run(&second, render(), false).await?.frame.unwrap().0;
            assert_eq!(label(&other), "2/0");
            Ok(())
        })
    }
}
