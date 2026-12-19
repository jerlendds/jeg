//! Machine discovery and lifecycle over host-managed connections.
mod core_transport;
pub use core_transport::CoreTransport;
mod lifecycle;
mod settings;
pub use lifecycle::*;

impl CoreTransport {
    pub fn connected(
        connection: std::sync::Arc<dyn crate::RemoteConnection>,
    ) -> Result<Self, Failure> {
        let crate::RemoteConnectionOptions::Ssh(options) = connection.connection_options() else {
            return Err(Failure::Unsupported);
        };
        if connection.remote_platform().os != crate::RemoteOs::Linux {
            return Err(Failure::Unsupported);
        }
        Ok(Self::new(options.jeg_address(), move |script| {
            if connection.has_been_killed() {
                return Err(Failure::Disconnected);
            }
            let template = connection
                .build_command(
                    Some("sh".into()),
                    &["-c".into(), script.into()],
                    &Default::default(),
                    None,
                    None,
                    crate::Interactive::No,
                )
                .map_err(|_| Failure::Disconnected)?;
            let mut command = std::process::Command::new(template.program);
            command
                .args([
                    "-oBatchMode=yes",
                    "-oStrictHostKeyChecking=yes",
                    "-oConnectTimeout=10",
                    "-oServerAliveInterval=10",
                    "-oServerAliveCountMax=2",
                ])
                .args(template.args)
                .envs(template.env);
            Ok(command)
        }))
    }
}
