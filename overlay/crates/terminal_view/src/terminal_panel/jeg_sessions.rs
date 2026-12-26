use super::*;
use terminal::jeg_service::{Backend, Client, Reply, Request, linux};

impl TerminalPanel {
    fn contains_session(&self, address: &str, cx: &App) -> bool {
        self.panes().into_iter().any(|pane| {
            pane.read(cx).items_of_type::<TerminalView>().any(|view| {
                view.read(cx).terminal().read(cx).service_address.as_deref() == Some(address)
            })
        })
    }

    pub(super) async fn restore_live_sessions(
        panel: WeakEntity<Self>,
        cx: &mut AsyncWindowContext,
    ) -> Result<()> {
        if std::env::var_os("JEG_TERMINAL_SERVICE").as_deref() == Some(std::ffi::OsStr::new("0")) {
            return Ok(());
        }
        let workspace = panel.read_with(cx, |panel, _| panel.workspace.clone())?;
        let Some(project) = workspace.read_with(cx, |workspace, cx| {
            (!terminal::HeadlessTerminal::is_enabled(cx)
                && is_enabled_in_workspace(workspace, cx)
                && !workspace.project().read(cx).is_remote())
            .then(|| workspace.project().clone())
        })?
        else {
            return Ok(());
        };

        let entries = cx
            .background_spawn(async {
                linux::ready()?;
                let Reply::List(entries) = Client.call(Request::List)? else {
                    anyhow::bail!("expected jegd session list")
                };
                anyhow::Ok(entries)
            })
            .await?;

        // Match mobile's Sessions command, including live shells without a keep flag.
        for info in entries.into_iter().filter(|info| info.status.live()) {
            let address = info.address;
            if panel.read_with(cx, |panel, cx| panel.contains_session(&address, cx))? {
                continue;
            }
            let result = project
                .update(cx, |project, cx| {
                    project.restore_terminal_shell(None, Some(address.clone()), cx)
                })
                .await;
            let Some(terminal) = result.log_err() else {
                continue;
            };
            panel.update_in(cx, |panel, window, cx| {
                // A tab may have been added while the relay was starting.
                if panel.contains_session(&address, cx) {
                    return;
                }
                let Some(owner) = workspace.upgrade() else {
                    return;
                };
                let database_id = owner.read(cx).database_id();
                let view = cx.new(|cx| {
                    TerminalView::new(
                        terminal,
                        workspace.clone(),
                        database_id,
                        project.downgrade(),
                        window,
                        cx,
                    )
                });
                panel.active_pane.update(cx, |pane, cx| {
                    let end = pane.items_len();
                    pane.add_item_inner(
                        Box::new(view),
                        false,
                        false,
                        end == 0,
                        Some(end),
                        window,
                        cx,
                    );
                });
            })?;
        }
        Ok(())
    }
}
