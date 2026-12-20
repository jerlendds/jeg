use super::*;
use gpui::{AppContext, PromptLevel, Subscription, Task};
use remote::{
    ConnectionState, RemoteClient, RemoteConnectionOptions,
    jeg_machines::{Action, CoreTransport, Failure, Machines, Status},
};

gpui::actions!(jeg, [ConnectCore]);

#[derive(Default)]
pub(crate) struct RemoteSession {
    subscription: Option<Subscription>,
    reconnecting: bool,
    pending: Option<Task<()>>,
    name: Option<String>,
    identity: Option<String>,
    status: Option<Status>,
    session: Option<Session>,
}

impl RemoteSession {
    fn apply(&mut self, status: Status, bytes: Option<Vec<u8>>) {
        self.status = Some(status);
        let Some(Status::Ready(service)) = &self.status else {
            return;
        };
        self.identity = Some(service.identity.clone());
        let session = self
            .session
            .get_or_insert_with(|| Session::new(service.identity.clone()));
        let snapshot = bytes
            .and_then(|bytes| serde_json::from_slice::<Tree>(&bytes).ok())
            .filter(|tree| tree.machine == "local")
            .map(|mut tree| {
                tree.machine = service.identity.clone();
                tree
            });
        if session.refresh(snapshot).is_err() {
            self.status = Some(Status::Unavailable(Failure::Document));
        }
    }

    pub(super) fn chrome(&self) -> serde_json::Value {
        use serde_json::json;
        let mut data = match &self.status {
            None => return json!(null),
            Some(Status::Loading) => json!({"status":"loading","spaces":[]}),
            Some(Status::Unavailable(reason)) => {
                json!({"status":"unavailable","error":format!("{reason:?}"),"spaces":[]})
            }
            Some(Status::Replaced { .. }) => {
                json!({"status":"unavailable","error":"Machine identity changed","spaces":[]})
            }
            Some(Status::Ready(_)) => {
                let tree = self.session.as_ref().unwrap().tree();
                let spaces = tree
                    .spaces
                    .iter()
                    .map(|space| space.chrome(&tree.machine))
                    .collect::<Vec<_>>();
                json!({"status":"ready","spaces":spaces})
            }
        };
        // Explicit SSH connections are staged as temporary in refresh_core.
        data["temporary"] = json!(true);
        data["name"] = json!(self.name);
        data["machine"] = json!(self.identity);
        data
    }
}

impl Workspace {
    pub(crate) fn connect_jeg_core(
        &mut self,
        _: &ConnectCore,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.project().read(cx).remote_client() else {
            drop(window.prompt(
                PromptLevel::Warning,
                "Open an SSH project to connect to Jeg core.",
                None,
                &["OK"],
                cx,
            ));
            return;
        };
        if self.jeg_remote.subscription.is_none() {
            self.jeg_remote.subscription =
                Some(cx.observe_in(&client, window, |this, client, window, cx| {
                    match client.read(cx).connection_state() {
                        ConnectionState::Reconnecting | ConnectionState::Disconnected => {
                            this.jeg_remote.reconnecting = true;
                            this.jeg_remote.pending = None;
                            this.jeg_remote.status =
                                Some(Status::Unavailable(Failure::Disconnected));
                            cx.notify();
                        }
                        ConnectionState::Connected if this.jeg_remote.reconnecting => {
                            this.jeg_remote.reconnecting = false;
                            this.refresh_core(client.clone(), window, cx);
                        }
                        _ => {}
                    }
                }));
        }
        self.refresh_core(client, window, cx);
    }

    fn refresh_core(
        &mut self,
        client: Entity<RemoteClient>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let connection = client.read(cx).connection();
        if let Some(connection) = &connection
            && let RemoteConnectionOptions::Ssh(options) = connection.connection_options()
        {
            self.jeg_remote.name = Some(options.host.to_string());
        }
        let expected = self.jeg_remote.identity.clone();
        self.jeg_remote.status = Some(Status::Loading);
        cx.notify();
        let read = cx.background_spawn(async move {
            let connection = connection.ok_or(Failure::Disconnected)?;
            let RemoteConnectionOptions::Ssh(options) = connection.connection_options() else {
                return Err(Failure::Unsupported);
            };
            let address = options.jeg_address();
            let mut transport = CoreTransport::connected(connection)?;
            let mut machines = Machines::new("local".into());
            let action = if expected.is_some() {
                Action::Reconnect
            } else {
                Action::Onboard
            };
            machines.register(address.clone(), options.host.to_string(), true, expected);
            let status = machines.perform(&address, action, &mut transport)?.clone();
            Ok((status, transport.document))
        });
        self.jeg_remote.pending = Some(cx.spawn_in(window, async move |this, cx| {
            let (status, document) = read.await.unwrap_or_else(|err| (Status::Unavailable(err), None));
            let _ = this.update_in(cx, |this, window, cx| {
                this.jeg_remote.apply(status, document);
                let message = match &this.jeg_remote.status {
                    Some(Status::Replaced { .. }) => "Machine identity changed. Verify the SSH destination before opening a new workspace.",
                    Some(Status::Unavailable(Failure::Authentication)) => "SSH login failed. Sign in again and retry Connect Core.",
                    Some(Status::Unavailable(Failure::HostKey)) => "Verify the SSH host key before retrying Connect Core.",
                    Some(Status::Unavailable(Failure::VersionMismatch)) => "Incompatible Jeg core. Install matching ja and jegd binaries and retry Connect Core.",
                    Some(Status::Unavailable(Failure::Unsupported)) => "Core installation requires a Linux SSH host matching the local Linux architecture.",
                    Some(Status::Unavailable(Failure::Document)) => "Could not refresh the remote session document. Retry Connect Core.",
                    Some(Status::Unavailable(Failure::Provisioning)) => "Could not install or start remote ja and jegd. Check the binaries and retry Connect Core.",
                    Some(Status::Unavailable(_)) => "SSH disconnected. Reconnect and retry Connect Core.",
                    _ => { cx.notify(); return; }
                };
                drop(window.prompt(PromptLevel::Warning,message,None,&["OK"],cx));
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
#[test]
fn remote_snapshot_recovery() {
    let mut remote = RemoteSession {
        status: Some(Status::Loading),
        ..Default::default()
    };
    let ready = Status::Ready(remote::jeg_machines::Service {
        identity: "fixture".into(),
        update_available: None,
        linux_linger_disabled: None,
    });
    remote.apply(ready.clone(), Some(b"invalid".to_vec()));
    assert_eq!(remote.chrome()["status"], "unavailable");
    let snapshot = |revision, name: &str| {
        serde_json::to_vec(&serde_json::json!({
        "machine":"local","revision":revision,
        "spaces":[{"id":"s","workspace":"w","name":name,"tabs":[
            {"id":"t","name":null,"cwd":"/","layout":{"Pane":{"id":"p","slot":0,"content":"Editor"}}}
        ]}]
    })).unwrap()
    };
    remote.apply(ready.clone(), Some(snapshot(1, "Before")));
    assert_eq!(remote.chrome()["spaces"][0]["title"], "Before");
    remote.apply(Status::Unavailable(Failure::Disconnected), None);
    assert_eq!(remote.chrome()["status"], "unavailable");
    assert_eq!(remote.chrome()["spaces"], serde_json::json!([]));
    for _ in 0..2 {
        remote.apply(ready.clone(), Some(snapshot(2, "After")));
        let chrome = remote.chrome();
        assert_eq!(chrome["spaces"].as_array().unwrap().len(), 1);
        assert_eq!(chrome["spaces"][0]["title"], "After");
        assert_eq!(chrome["spaces"][0]["machine"], "fixture");
    }
}
