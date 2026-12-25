//! Tests of profiles through the SDK, against a live daemon: profiles
//! are checked, kept across a restart, replaced and deleted.

use ctrlassist::{DaemonClient, ErrorCode, StateEvent, StateWatcher, StateWatcherConfig};

use crate::client::{eventually, next_matching, socket, start_daemon};

const RIGHT: &str = include_str!("../../../ctrlassist-protocol/tests/it/fixtures/preset.toml");

fn changed(name: &str) -> StateEvent {
    StateEvent::ProfileChanged {
        profile: name.to_string(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_is_checked_kept_replaced_and_deleted() {
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = DaemonClient::connect(&socket).unwrap();
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    next_matching(&mut watcher, |e| {
        *e == StateEvent::Hydrated(ctrlassist::Service::Daemon)
    })
    .await;
    // The default profile is there from the start, with its pads still
    // to be chosen.
    let names = |client: &DaemonClient| -> Vec<String> {
        let kept = client.list_profiles().unwrap();
        kept.into_iter().map(|profile| profile.name).collect()
    };
    assert_eq!(names(&client), ["default"]);
    let default = client.profile("default").unwrap().unwrap();
    assert_eq!(default.unset, ["primary", "assist"]);
    assert_eq!(default.problem, None);
    assert_eq!(client.profile("couch").unwrap(), None);

    // Validating a profile doesn't keep it, and says where the profile
    // is wrong.
    assert_eq!(client.validate_profile(RIGHT).await.unwrap(), None);
    let problem = client
        .validate_profile("[node.share]\ndemux = \"unicast\"\ninput = \"nobody\"\noutputs = 2\n")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(problem.at, "node.share.input");
    assert!(problem.to_string().starts_with("node.share.input: "));
    // A preset whose pads are still to be chosen can't run, so it
    // doesn't validate.
    let unchosen = client.validate_profile("mode = \"priority\"\n").await;
    assert_eq!(unchosen.unwrap().unwrap().at, "mode");
    assert_eq!(names(&client), ["default"]);

    client.put_profile("couch", RIGHT).await.unwrap();
    next_matching(&mut watcher, |e| *e == changed("couch")).await;
    let kept = client.profile("couch").unwrap().unwrap();
    assert_eq!((kept.name.as_str(), kept.toml.as_str()), ("couch", RIGHT));
    assert_eq!(kept.problem, None);

    // An invalid profile is refused with where and what the problem is,
    // and the kept profile stays.
    let refused = client
        .put_profile("couch", "mode = \"priority\"\npad = \"model:054c:09cc\"\n")
        .await
        .unwrap_err();
    assert_eq!(refused.rpc_code(), Some(ErrorCode::InvalidProfile));
    assert!(refused.to_string().starts_with("pad: "), "{refused}");
    let refused = client.put_profile("Not A Name", RIGHT).await.unwrap_err();
    assert_eq!(refused.rpc_code(), Some(ErrorCode::BadRequest));
    assert_eq!(client.profile("couch").unwrap().unwrap().toml, RIGHT);

    // A daemon that starts later still has the profile, from the first
    // state it publishes.
    daemon.stop().await;
    next_matching(&mut watcher, |e| *e == StateEvent::DaemonDisappeared).await;
    assert!(client.list_profiles().unwrap().is_empty());
    let daemon = start_daemon(&socket).await;
    next_matching(&mut watcher, |e| {
        *e == StateEvent::Hydrated(ctrlassist::Service::Daemon)
    })
    .await;
    let names: Vec<String> = client
        .list_profiles()
        .unwrap()
        .into_iter()
        .map(|profile| profile.name)
        .collect();
    assert_eq!(names, ["couch", "default"]);

    // The profile is replaced, then deleted.
    let other = RIGHT.replace("priority", "average");
    client.put_profile("couch", &other).await.unwrap();
    eventually("the replacement never arrived", async || {
        client.profile("couch").unwrap().unwrap().toml == other
    })
    .await;
    client.delete_profile("couch").await.unwrap();
    eventually("the profile never went", async || {
        client.profile("couch").unwrap().is_none()
    })
    .await;
    let unknown = client.delete_profile("couch").await.unwrap_err();
    assert_eq!(unknown.rpc_code(), Some(ErrorCode::UnknownProfile));
    // The default profile can't be deleted, and doesn't run until its
    // pads are chosen.
    let reserved = client.delete_profile("default").await.unwrap_err();
    assert_eq!(reserved.rpc_code(), Some(ErrorCode::ProfileReserved));
    let unready = client.start_setup("default").await.unwrap_err();
    assert_eq!(unready.rpc_code(), Some(ErrorCode::InvalidProfile));
    daemon.stop().await;
}

/// Checks that `reload` picks up profile files changed by some other
/// way than through the daemon, and reports what it found: new and
/// changed profiles, profiles that are gone, and profiles with a
/// problem, which are still listed.
#[tokio::test(flavor = "multi_thread")]
async fn a_reload_takes_up_profiles_written_by_hand() {
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = DaemonClient::connect(&socket).unwrap();
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    next_matching(&mut watcher, |e| {
        *e == StateEvent::Hydrated(ctrlassist::Service::Daemon)
    })
    .await;
    client.put_profile("couch", RIGHT).await.unwrap();
    client.put_profile("desk", RIGHT).await.unwrap();
    eventually("the profiles never arrived", async || {
        client.list_profiles().unwrap().len() == 3
    })
    .await;
    // Nothing changed on disk, so there is nothing to report.
    assert_eq!(client.reload().await.unwrap(), Default::default());

    let profiles = socket.with_file_name("config").join("profiles");
    let other = RIGHT.replace("priority", "average");
    std::fs::write(profiles.join("couch.toml"), &other).unwrap();
    std::fs::write(profiles.join("den.toml"), "mode = \"sideways\"\n").unwrap();
    std::fs::write(profiles.join("Not A Name.toml"), RIGHT).unwrap();
    std::fs::remove_file(profiles.join("desk.toml")).unwrap();
    // Until it is told to reload, the daemon keeps using what it last
    // read.
    assert_eq!(client.profile("couch").unwrap().unwrap().toml, RIGHT);

    let reloaded = client.reload().await.unwrap();
    assert_eq!(reloaded.changed, ["couch", "den"]);
    assert_eq!(reloaded.removed, ["desk"]);
    assert!(reloaded.updating.is_empty(), "nothing runs");
    assert_eq!(reloaded.wrong.len(), 1);
    assert_eq!(reloaded.wrong[0].name, "den");
    assert!(reloaded.wrong[0].problem.is_some());
    eventually("the reload's changes never arrived", async || {
        let names: Vec<String> = client
            .list_profiles()
            .unwrap()
            .into_iter()
            .map(|profile| profile.name)
            .collect();
        names == ["couch", "default", "den"]
            && client.profile("couch").unwrap().unwrap().toml == other
    })
    .await;
    assert!(client.profile("den").unwrap().unwrap().problem.is_some());
    daemon.stop().await;
}

/// Checks that a client has a preset's fields without asking for them:
/// the SDK has asked the daemon by the time the mirror is hydrated, and
/// what it keeps is what the daemon serves. When the daemon goes they
/// are cleared, with an event, and the next daemon is asked again.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_has_a_preset_s_fields_by_the_time_it_is_hydrated() {
    use ctrlassist::{PresetForm, form};
    let (_dir, socket) = socket();
    let client = DaemonClient::connect(&socket).unwrap();
    let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
    assert_eq!(client.preset_form().unwrap(), PresetForm::Pending);
    for _lifetime in 0..2 {
        let daemon = start_daemon(&socket).await;
        // The fields' event comes before the one for hydration.
        next_matching(&mut watcher, |event| {
            *event == StateEvent::PresetFormChanged
        })
        .await;
        next_matching(&mut watcher, |event| {
            *event == StateEvent::Hydrated(ctrlassist::Service::Daemon)
        })
        .await;
        let form = client.preset_form().unwrap();
        assert_eq!(form, PresetForm::Served(form::fields()));
        // The snapshot holds each part as its own read returns it.
        let snapshot = client.snapshot();
        assert!(snapshot.hydrated);
        assert_eq!(snapshot.preset_form, form);
        assert_eq!(snapshot.daemon, client.daemon_state().unwrap());
        assert_eq!(snapshot.pads, client.list_pads().unwrap());
        assert_eq!(snapshot.identities, client.list_identities().unwrap());
        assert_eq!(snapshot.profiles, client.list_profiles().unwrap());
        assert_eq!(snapshot.setups, client.list_setups().unwrap());
        assert!(!snapshot.profiles.is_empty(), "the default profile is kept");
        assert_eq!(form.fields(), client.fetch_preset_form().await.unwrap());
        daemon.stop().await;
        next_matching(&mut watcher, |event| {
            *event == StateEvent::PresetFormChanged
        })
        .await;
        assert_eq!(client.preset_form().unwrap(), PresetForm::Pending);
        eventually("the mirror never emptied", async || {
            client.snapshot() == ctrlassist::Snapshot::default()
        })
        .await;
    }
}

/// Checks that the daemon describes a preset's fields, and that it
/// keeps a profile written from that description alone.
#[tokio::test(flavor = "multi_thread")]
async fn the_daemon_serves_a_preset_s_fields_and_keeps_what_they_write() {
    use ctrlassist::form;
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = DaemonClient::connect(&socket).unwrap();
    let fields = client.fetch_preset_form().await.unwrap();
    assert_eq!(fields, form::fields());
    assert_eq!(fields[0].key, form::PRESET);

    let mut values = form::Values::new();
    for (key, value) in [
        ("mode", "average"),
        ("primary", "0a:1b:2c:3d:4e:14"),
        ("assist", "model:054c:09cc"),
        ("rumble", "assist"),
        ("managed", "true"),
    ] {
        values.insert(key.to_string(), value.to_string());
    }
    let toml = form::to_toml(&fields, &values);
    client.put_profile("couch", &toml).await.unwrap();
    eventually("the profile never arrived", async || {
        client.profile("couch").unwrap().is_some()
    })
    .await;
    let kept = client.profile("couch").unwrap().unwrap();
    assert_eq!(kept.problem, None);
    let read = form::from_toml(&fields, &kept.toml).unwrap();
    assert_eq!(read["rumble"], "assist");
    assert_eq!(read["identity"], "generic");
    daemon.stop().await;
}
