use super::{Address, Machines};
use crate::SshConnectionOptions;

impl Machines {
    /// Import the host's approved settings and already parsed OpenSSH aliases.
    /// Existing identities and transient entries are preserved across discovery.
    pub fn discover(
        &mut self,
        ssh: impl IntoIterator<Item = settings_content::SshConnection>,
        aliases: impl IntoIterator<Item = String>,
        wsl: impl IntoIterator<Item = settings_content::WslConnection>,
    ) {
        let mut configured = std::collections::BTreeSet::new();
        for host in ssh {
            configured.insert(host.host.clone());
            let label = host.nickname.clone().unwrap_or_else(|| host.host.clone());
            self.register(
                SshConnectionOptions::from(host).jeg_address(),
                label,
                false,
                None,
            );
        }
        for alias in aliases {
            if configured.contains(&alias) || alias.is_empty() || alias.contains(['*', '?', '!']) {
                continue;
            }
            self.register(
                Address::Ssh {
                    alias: alias.clone(),
                    user: None,
                    port: None,
                },
                alias,
                false,
                None,
            );
        }
        for guest in wsl {
            self.register(
                Address::Wsl {
                    distro: guest.distro_name.clone(),
                    user: guest.user,
                },
                guest.distro_name,
                false,
                None,
            );
        }
    }
}
