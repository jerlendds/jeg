use super::*;

struct Fake(Result<Service, Failure>);
impl Transport for Fake {
    fn request(
        &mut self,
        _: &Address,
        action: &Action,
        expected: Option<&str>,
    ) -> Result<Service, Failure> {
        if let Action::AcceptReplacement(id) = action {
            assert_eq!(expected, Some(id.as_str()));
        }
        if *action == Action::UpdateJegService {
            assert_eq!(expected, Some("first"));
        }
        self.0.clone()
    }
}
fn peer(id: &str) -> Fake {
    Fake(Ok(Service {
        identity: id.into(),
        update_available: None,
        linux_linger_disabled: None,
    }))
}
fn named() -> Address {
    Address::Ssh {
        alias: "build-prod".into(),
        user: Some("alice".into()),
        port: Some(2222),
    }
}
#[test]
fn named_and_temporary() {
    let mut machines = Machines::new("desktop".into());
    assert_eq!(
        machines.get(&Address::Local).unwrap().identity(),
        Some("desktop")
    );
    let a = named();
    assert_eq!(a.login().unwrap(), "ssh -p 2222 -l alice build-prod");
    machines.register(a.clone(), "Build".into(), true, None);
    machines.rename(&a, "Test".into()).unwrap();
    assert_eq!(machines.list(true).count(), 1);
    assert_eq!(machines.list(false).count(), 2);
    machines.remove(&a).unwrap();
    assert_eq!(
        machines.perform(&a, Action::Probe, &mut peer("first")),
        Err(Failure::UnknownMachine)
    );
    assert_eq!(machines.list(false).count(), 1);
    for alias in ["-o", "a b", "x;echo", "x\n", "*.net"] {
        assert!(
            Address::Ssh {
                alias: alias.into(),
                user: None,
                port: None
            }
            .login()
            .is_none()
        );
    }
}
#[test]
fn retry_login_and_reverify() {
    let mut machines = Machines::new("desktop".into());
    let a = named();
    machines.register(a.clone(), "Build".into(), false, Some("old".into()));
    for error in [
        Failure::Disconnected,
        Failure::Authentication,
        Failure::HostKey,
    ] {
        assert_eq!(
            machines
                .perform(&a, Action::Reconnect, &mut Fake(Err(error.clone())))
                .unwrap(),
            &Status::Unavailable(error)
        );
        assert_eq!(machines.get(&a).unwrap().identity(), Some("old"));
    }
    assert!(matches!(
        machines.perform(&a, Action::Login, &mut peer("new")),
        Ok(Status::Replaced { .. })
    ));
    assert!(
        machines
            .perform(
                &a,
                Action::AcceptReplacement("wrong".into()),
                &mut peer("wrong")
            )
            .is_err()
    );
    machines
        .perform(
            &a,
            Action::AcceptReplacement("new".into()),
            &mut peer("changed"),
        )
        .unwrap();
    assert_eq!(machines.get(&a).unwrap().identity(), Some("old"));
    machines
        .perform(
            &a,
            Action::AcceptReplacement("changed".into()),
            &mut peer("changed"),
        )
        .unwrap();
    assert_eq!(machines.get(&a).unwrap().identity(), Some("changed"));
}
#[test]
fn explicit_service_actions() {
    let mut machines = Machines::new("desktop".into());
    let a = named();
    machines.register(a.clone(), "Build".into(), false, None);
    let mut remote = peer("first");
    machines.perform(&a, Action::Onboard, &mut remote).unwrap();
    assert_eq!(machines.get(&a).unwrap().linger_guidance(), None);
    assert_eq!(
        machines.perform(&a, Action::UpdateJegService, &mut remote),
        Err(Failure::InvalidAction)
    );
    let service = remote.0.as_mut().unwrap();
    service.update_available = Some(true);
    service.linux_linger_disabled = Some(true);
    machines.perform(&a, Action::Probe, &mut remote).unwrap();
    assert!(machines.get(&a).unwrap().linger_guidance().is_some());
    machines
        .perform(&a, Action::UpdateJegService, &mut peer("first"))
        .unwrap();
}
#[test]
fn guest_paths_are_distro_scoped() {
    let guest = Address::Wsl {
        distro: "Ubuntu".into(),
        user: None,
    };
    assert_eq!(
        guest.guest_path(r"\\wsl$\Ubuntu\home\alice").as_deref(),
        Some("/home/alice")
    );
    assert_eq!(
        guest.guest_path("//wsl.localhost/ubuntu").as_deref(),
        Some("/")
    );
    for path in ["//wsl$/Debian/home", "//wsl$/Ubuntu/../other", "C:/host"] {
        assert_eq!(guest.guest_path(path), None);
    }
}
