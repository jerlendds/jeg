use anyhow::Result;
use editor::Editor;
use gpui::{
    AppContext as _, ClipboardItem, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable,
    RenderImage, Task, img,
};
use std::{
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use terminal::jeg_service::linux::mobile::{self, Admin, Listener, Progress, Ticket};
use ui::{TintColor, Tooltip, prelude::*};
use workspace::{ModalView, Workspace};

gpui::actions!(
    jeg,
    [
        /// Pair a phone with this computer, manage devices or stop mobile access.
        PairMobileDevice,
    ]
);

// Publish only local folders, in the same order as Jeg's recent project picker.
fn refresh_recent(workspace: &Workspace, cx: &mut Context<Workspace>) {
    let db = workspace::WorkspaceDb::global(cx);
    let fs = workspace.project().read(cx).fs().clone();
    cx.spawn(async move |_, cx| {
        cx.background_executor().timer(Duration::from_secs(2)).await;
        let Ok(entries) = db.recent_project_workspaces(fs.as_ref()).await else {
            return;
        };
        let roots = entries
            .into_iter()
            .filter(|entry| matches!(entry.location, workspace::SerializedWorkspaceLocation::Local))
            .flat_map(|entry| entry.paths.paths().to_vec())
            .collect::<Vec<_>>();
        cx.background_executor()
            .spawn(async move {
                if let Err(error) = mobile::publish_recent(roots) {
                    log::warn!("Cannot publish mobile workspace folders: {error}");
                }
            })
            .await;
    })
    .detach();
}

pub(super) fn register(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    refresh_recent(workspace, cx);
    cx.observe_window_activation(window, |workspace, window, cx| {
        if window.is_window_active() {
            refresh_recent(workspace, cx);
        }
    })
    .detach();
    workspace.register_action(|workspace, _: &PairMobileDevice, window, cx| {
        let project = workspace.project().read(cx);
        let projects = if project.is_local() && !project.is_via_remote_server() {
            project
                .visible_worktrees(cx)
                .map(|root| root.read(cx).abs_path().to_path_buf())
                .collect()
        } else {
            Vec::new()
        };
        workspace.toggle_modal(window, cx, move |window, cx| {
            Pairing::new(projects, window, cx)
        });
    });
}

struct Code {
    ticket: Ticket,
    address: SocketAddr,
    image: Arc<RenderImage>,
    copied: bool,
}

impl Code {
    fn new(epoch: String, address: SocketAddr) -> Result<Self> {
        let ticket = mobile::present(epoch, address.ip())?;
        let qr = ticket.qr()?;
        // Preserve the four-module quiet zone and use opaque pixels in every theme.
        let width = qr.width() as u32;
        let side = (width + 8) * 8;
        let bitmap = image::RgbaImage::from_fn(side, side, |x, y| {
            let (x, y) = (x / 8, y / 8);
            let shade = if (4..width + 4).contains(&x) && (4..width + 4).contains(&y) {
                qr[((x - 4) as usize, (y - 4) as usize)].select(0, 255)
            } else {
                255
            };
            image::Rgba([shade, shade, shade, 255])
        });
        Ok(Self {
            ticket,
            address,
            image: Arc::new(RenderImage::new([image::Frame::new(bitmap)])),
            copied: false,
        })
    }
}

#[derive(Clone)]
enum Confirmation {
    Stop(String),
    Revoke { id: String, name: String },
}

enum Operation {
    Load,
    Pair {
        epoch: Option<String>,
        address: SocketAddr,
        projects: Vec<PathBuf>,
    },
    Confirm(Confirmation),
    Poll,
}

struct Update {
    listener: Option<Listener>,
    interfaces: Option<Vec<(String, IpAddr)>>,
    new_code: Option<Result<Code>>,
}

impl Operation {
    fn run(self) -> Result<Update> {
        let mut interfaces = None;
        let mut new_code = None;
        match self {
            Self::Load => interfaces = Some(mobile::interfaces()?),
            Self::Pair {
                epoch,
                address,
                projects,
            } => {
                let epoch = match epoch {
                    Some(epoch) => epoch,
                    None => mobile::start(address, projects)?.epoch,
                };
                // Starting the listener may succeed even when all device slots
                // are taken. Still fetch status so Stop and Revoke are available.
                new_code = Some(Code::new(epoch, address));
            }
            Self::Confirm(Confirmation::Revoke { id, .. }) => {
                mobile::control(Admin::Revoke(id))?;
            }
            Self::Confirm(Confirmation::Stop(epoch)) => {
                mobile::control(Admin::Stop { epoch })?;
                return Ok(Update {
                    listener: None,
                    interfaces: Some(mobile::interfaces()?),
                    new_code,
                });
            }
            Self::Poll => {}
        }
        Ok(Update {
            listener: mobile::status()?,
            interfaces,
            new_code,
        })
    }
}

struct Pairing {
    focus: FocusHandle,
    port: Entity<Editor>,
    projects: Vec<PathBuf>,
    interfaces: Vec<(String, IpAddr)>,
    selected: Option<IpAddr>,
    listener: Option<Listener>,
    code: Option<Code>,
    confirmation: Option<Confirmation>,
    paired_id: Option<String>,
    error: Option<String>,
    busy: bool,
    task: Option<Task<()>>,
}

impl Pairing {
    fn new(projects: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let port = cx.new(|cx| {
            let mut editor = Editor::single_line(window, cx);
            editor.set_text(mobile::DEFAULT_PORT.to_string(), window, cx);
            editor
        });
        let mut view = Self {
            focus: cx.focus_handle(),
            port,
            projects,
            interfaces: Vec::new(),
            selected: None,
            listener: None,
            code: None,
            confirmation: None,
            paired_id: None,
            error: None,
            busy: false,
            task: None,
        };
        cx.on_release(|this, cx| this.clear_code(cx)).detach();
        view.perform(Operation::Load, cx);
        view
    }

    fn clear_code(&mut self, cx: &mut App) {
        if let Some(code) = self.code.take() {
            cx.drop_image(code.image, None);
        }
    }

    fn perform(&mut self, mut operation: Operation, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.paired_id = None;
        self.error = None;
        self.confirmation = None;
        self.clear_code(cx);
        cx.notify();
        // One task owns the refresh loop. A new operation cancels the old
        // reader so that a late poll cannot replace the new ticket or device list.
        self.task = Some(cx.spawn(async move |this, cx| {
            loop {
                let result = cx
                    .background_executor()
                    .spawn(async move { operation.run() })
                    .await;
                let Ok(again) = this.update(cx, |this, cx| {
                    this.busy = false;
                    let received = result.is_ok();
                    match result {
                        Ok(update) => this.apply(update, cx),
                        Err(error) => {
                            this.clear_code(cx);
                            this.error = Some(format!("{error:#}"));
                        }
                    }
                    cx.notify();
                    received && this.listener.is_some()
                }) else {
                    break;
                };
                if !again {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
                operation = Operation::Poll;
            }
        }));
    }

    fn apply(&mut self, update: Update, cx: &mut Context<Self>) {
        if let Some(interfaces) = update.interfaces {
            self.interfaces = interfaces;
        }
        if self.listener.as_ref().map(|info| &info.epoch)
            != update.listener.as_ref().map(|info| &info.epoch)
        {
            self.confirmation = None;
            self.paired_id = None;
            self.error = None;
        }
        self.listener = update.listener;
        match update.new_code {
            Some(Ok(code)) => self.code = Some(code),
            Some(Err(error)) => self.error = Some(format!("{error:#}")),
            None => {}
        }
        if !self.choices().any(|(_, ip)| Some(*ip) == self.selected) {
            let first = self.choices().next().map(|(_, ip)| *ip);
            self.selected = first;
        }

        if self.code.is_some() {
            match self.progress() {
                Some(Progress::Waiting(_)) => {}
                Some(Progress::Paired(id)) => {
                    self.paired_id = Some(id.clone());
                    self.clear_code(cx);
                }
                None => {
                    self.clear_code(cx);
                    self.error = Some(
                        if self.listener.is_some() {
                            "The code expired or was replaced. Show a new code to pair again."
                        } else {
                            "The listener stopped. Start mobile access again to pair."
                        }
                        .into(),
                    );
                }
            }
        }
    }

    fn progress(&self) -> Option<&Progress> {
        let (tag, progress) = self.listener.as_ref()?.ticket.as_ref()?;
        (tag == &self.code.as_ref()?.ticket.tag).then_some(progress)
    }

    fn choices(&self) -> impl Iterator<Item = &(String, IpAddr)> {
        self.interfaces.iter().filter(|(_, ip)| {
            self.listener
                .as_ref()
                .is_none_or(|listener| mobile::can_advertise(listener.address.ip(), *ip))
        })
    }

    fn pair(&mut self, cx: &mut Context<Self>) {
        let Some(ip) = self.selected else { return };
        let port = if let Some(info) = &self.listener {
            info.address.port()
        } else {
            let Ok(port) = self
                .port
                .read(cx)
                .text(cx)
                .trim()
                .parse::<std::num::NonZeroU16>()
            else {
                self.error = Some("Enter a port from 1 to 65535.".into());
                cx.notify();
                return;
            };
            port.get()
        };
        self.perform(
            Operation::Pair {
                epoch: self.listener.as_ref().map(|info| info.epoch.clone()),
                address: SocketAddr::new(ip, port),
                projects: self.projects.clone(),
            },
            cx,
        );
    }

    fn confirm(&mut self, action: Confirmation, cx: &mut Context<Self>) {
        self.confirmation = Some(action);
        self.error = None;
        self.paired_id = None;
        cx.notify();
    }
}

impl EventEmitter<DismissEvent> for Pairing {}
impl ModalView for Pairing {
    fn fade_out_background(&self) -> bool {
        true
    }
}
impl Focusable for Pairing {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn note(text: impl Into<SharedString>) -> Label {
    Label::new(text).size(LabelSize::Small).color(Color::Muted)
}

impl Pairing {
    fn setup(&self, cx: &Context<Self>) -> Div {
        let active = self.listener.as_ref();
        let wildcard = active.is_some_and(|info| info.address.ip().is_unspecified());
        let mut body = v_flex().gap_3().w_full();
        if self.selected.is_none() {
            let reason = match active {
                Some(info) if info.address.ip().is_loopback() => {
                    "This listener only accepts connections from this computer. Stop access, then choose a Wi-Fi or VPN address."
                }
                Some(_) => {
                    "The listener has no matching network address. Reconnect to its network or stop access to choose another address."
                }
                None => {
                    "No network address found. Connect to Wi-Fi, Ethernet or a VPN, then refresh."
                }
            };
            return body.child(Label::new(reason).color(Color::Warning));
        }
        if active.is_none() || wildcard {
            body = body
                .child(Label::new(if wildcard {
                    "The listener uses all interfaces. Choose the address to put in the code."
                } else {
                    "Choose a network this computer shares with your phone."
                }))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .children(self.choices().enumerate().map(|(index, (name, ip))| {
                            let ip = *ip;
                            let selected = Some(ip) == self.selected;
                            Button::new(("mobile-ip", index), format!("{name}  {ip}"))
                                .tab_index(0isize)
                                .style(if selected {
                                    ButtonStyle::Tinted(TintColor::Accent)
                                } else {
                                    ButtonStyle::Outlined
                                })
                                .start_icon(Icon::new(if selected {
                                    IconName::Check
                                } else {
                                    IconName::SignalHigh
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.selected = Some(ip);
                                    cx.notify();
                                }))
                        })),
                );
        }
        let label = if active.is_none() {
            "Start and show QR code"
        } else if active.is_some_and(|info| matches!(info.ticket, Some((_, Progress::Waiting(_)))))
        {
            "Replace pending code"
        } else {
            "Show QR code"
        };
        body.child(
            h_flex()
                .w_full()
                .gap_2()
                .when(active.is_none(), |row| {
                    row.child(Label::new("Port")).child(
                        div()
                            .w(px(88.))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(cx.theme().colors().border)
                            .bg(cx.theme().colors().editor_background)
                            .child(self.port.clone()),
                    )
                })
                .child(div().flex_1())
                .child(
                    Button::new("mobile-pair", label)
                        .style(ButtonStyle::Tinted(TintColor::Accent))
                        .start_icon(Icon::new(IconName::Link))
                        .tab_index(0isize)
                        .on_click(cx.listener(|this, _, _, cx| this.pair(cx))),
                ),
        )
    }

    fn scan(&self, code: &Code, seconds: u64, window: &Window, cx: &Context<Self>) -> Div {
        let narrow = window.viewport_size().width < px(560.);
        let layout = if narrow {
            v_flex().items_center()
        } else {
            h_flex()
        };
        layout
            .gap_4()
            .w_full()
            .child(img(code.image.clone()).flex_none().size(px(228.)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(Headline::new("Scan with Jeg").size(HeadlineSize::Small))
                    .child(Label::new(
                        "On your phone, open LAN settings, tap Scan QR code and confirm this address.",
                    ))
                    .child(Label::new(code.address.to_string()).color(Color::Accent))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Icon::new(IconName::Clock)
                                    .size(IconSize::Small)
                                    .color(Color::Muted),
                            )
                            .child(note(format!(
                                "Single use · {}:{:02} left",
                                seconds / 60,
                                seconds % 60
                            ))),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_1()
                            .child(
                                Button::new(
                                    "mobile-copy",
                                    if code.copied { "Copied" } else { "Copy code" },
                                )
                                .start_icon(Icon::new(if code.copied {
                                    IconName::Check
                                } else {
                                    IconName::Copy
                                }))
                                .style(ButtonStyle::Outlined)
                                .tab_index(0isize)
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Some(code) = this.code.as_mut() {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                code.ticket.code.clone(),
                                            ));
                                            code.copied = true;
                                            cx.notify();
                                        }
                                    },
                                )),
                            )
                            .child(
                                Button::new("mobile-renew", "New code")
                                    .tab_index(0isize)
                                    .on_click(cx.listener(|this, _, _, cx| this.pair(cx))),
                            ),
                    )
                    .child(note("Closing this dialog cancels an unused code.")),
            )
    }

    fn devices(&self, listener: &Listener, cx: &Context<Self>) -> Div {
        v_flex()
            .w_full()
            .gap_1()
            .pt_3()
            .border_t_1()
            .border_color(cx.theme().colors().border_variant)
            .child(note(format!("Paired devices · {}", listener.devices.len())))
            .children(listener.devices.iter().enumerate().map(|(index, device)| {
                let revoke = Confirmation::Revoke {
                    id: device.id.clone(),
                    name: device.name.clone(),
                };
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(Icon::new(IconName::SignalHigh).color(if device.connected {
                        Color::Success
                    } else {
                        Color::Muted
                    }))
                    .child(Label::new(device.name.clone()).flex_1().truncate())
                    .child(note(device.id.clone()))
                    .child(note(if device.connected {
                        "Online"
                    } else {
                        "Offline"
                    }))
                    .child(
                        Button::new(("revoke", index), "Revoke")
                            .color(Color::Error)
                            .tab_index(0isize)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.confirm(revoke.clone(), cx)),
                            ),
                    )
            }))
    }

    fn question(&self, confirmation: &Confirmation, cx: &Context<Self>) -> Div {
        let (text, label) = match confirmation {
            Confirmation::Stop(_) => (
                "Disconnect all phones and stop the listener? Paired devices keep their credentials. Desktop terminals stay open.".to_owned(),
                "Stop access",
            ),
            Confirmation::Revoke { id, name } => (
                format!("Revoke access for {name} ({id})? This device will disconnect and must pair again."),
                "Revoke access",
            ),
        };
        v_flex().gap_3().child(Label::new(text)).child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("mobile-cancel", "Cancel")
                        .tab_index(0isize)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirmation = None;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("mobile-confirm", label)
                        .style(ButtonStyle::Tinted(TintColor::Error))
                        .tab_index(0isize)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(action) = this.confirmation.take() {
                                this.perform(Operation::Confirm(action), cx);
                            }
                        })),
                ),
        )
    }
}

impl Render for Pairing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().w_full().gap_3().p_4();
        if self.busy {
            body = body.child(Label::new("Checking mobile access…"));
        } else if let Some(confirmation) = &self.confirmation {
            body = body.child(self.question(confirmation, cx));
        } else {
            if let Some(listener) = &self.listener {
                if let Some(device) = listener
                    .devices
                    .iter()
                    .find(|device| self.paired_id.as_ref() == Some(&device.id))
                {
                    body = body.child(
                        h_flex()
                            .gap_2()
                            .child(Icon::new(IconName::Check).color(Color::Success))
                            .child(
                                Label::new(format!("Paired with {}", device.name))
                                    .color(Color::Success)
                                    .truncate(),
                            ),
                    );
                }
                let epoch = listener.epoch.clone();
                body = body.child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .child(Icon::new(IconName::Server).color(Color::Success))
                        .child(
                            Label::new(format!("Listening on {}", listener.address))
                                .flex_1()
                                .truncate(),
                        )
                        .child(
                            Button::new("mobile-stop", "Stop access")
                                .tab_index(0isize)
                                .start_icon(Icon::new(IconName::Stop))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.confirm(Confirmation::Stop(epoch.clone()), cx);
                                })),
                        ),
                );
            }
            if let (Some(code), Some(Progress::Waiting(seconds))) = (&self.code, self.progress()) {
                body = body.child(self.scan(code, *seconds, window, cx));
            } else if self.error.is_none() || self.selected.is_some() {
                body = body.child(self.setup(cx));
            }
            if let Some(error) = &self.error {
                body = body.child(Label::new(error.clone()).color(Color::Error));
                if self.selected.is_none() {
                    body = body.child(
                        h_flex().justify_end().child(
                            Button::new("mobile-retry", "Refresh")
                                .tab_index(0isize)
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.perform(Operation::Load, cx)),
                                ),
                        ),
                    );
                }
            }
            if self.selected.is_some() || self.listener.is_some() {
                body = body.child(
                    v_flex().w_full().gap_1()
                        .child(Label::new("Paired devices can control terminals and edit files across your Linux account."))
                        .child(note("The listener stays on after you close Jeg. Use Stop access here to turn it off.")));
            }
            if let Some(listener) = &self.listener
                && !listener.devices.is_empty()
            {
                body = body.child(self.devices(listener, cx));
            }
        }
        v_flex()
            .key_context("MobilePairing")
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(DismissEvent)))
            .on_action(cx.listener(|this, _: &menu::Confirm, _, cx| {
                if this.code.is_none() && this.confirmation.is_none() && !this.busy {
                    this.pair(cx);
                }
            }))
            .elevation_3(cx)
            .occlude()
            .overflow_hidden()
            .w(px(568.).min(window.viewport_size().width * 0.94))
            .max_h(window.viewport_size().height * 0.78)
            .child(
                h_flex()
                    .w_full()
                    .flex_none()
                    .px_4()
                    .py_3()
                    .gap_2()
                    .border_b_1()
                    .border_color(cx.theme().colors().border_variant)
                    .child(Icon::new(IconName::Link).color(Color::Accent))
                    .child(Headline::new("Pair mobile device"))
                    .child(div().flex_1())
                    .when(self.code.is_none() && self.confirmation.is_none(), |row| {
                        row.child(
                            IconButton::new("mobile-refresh", IconName::RotateCw)
                                .tooltip(Tooltip::text("Refresh network and devices"))
                                .disabled(self.busy)
                                .tab_index(0isize)
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.perform(Operation::Load, cx)),
                                ),
                        )
                    })
                    .child(
                        IconButton::new("mobile-close", IconName::Close)
                            .tooltip(Tooltip::text("Close"))
                            .tab_index(0isize)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                    ),
            )
            .child(
                div()
                    .id("mobile-scroll")
                    .overflow_y_scroll()
                    .min_h_0()
                    .child(body),
            )
    }
}
