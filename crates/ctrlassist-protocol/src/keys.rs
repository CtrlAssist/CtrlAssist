//! Key-expression builders. One function per key family so the literal
//! shape exists in exactly one place.

/// Every liveliness token there is: the daemon's, and those its clients
/// declare through it.
pub fn alive_wild() -> String {
    "ctrlassist/alive/**".to_string()
}

/// Liveliness token declared by a running daemon.
pub fn daemon_alive() -> String {
    "ctrlassist/alive/daemon".to_string()
}

/// The liveliness token of one running client: `kind` is the client's
/// word for what it is, `instance` the id of the zenoh session that
/// declares it, and `release` the client's release. A token that is
/// there is a client that is there, and its key is all that is known of
/// it. None if `instance` or `release` couldn't be a key's segment and
/// be read back.
pub fn client_alive(kind: &str, instance: &str, release: &str) -> Option<String> {
    (is_word(kind) && is_instance(instance) && is_release(release))
        .then(|| format!("ctrlassist/alive/client/{kind}/{instance}/{release}"))
}

/// Every client's liveliness token.
pub fn client_alive_wild() -> String {
    "ctrlassist/alive/client/**".to_string()
}

/// The liveliness token of every running client of `kind`.
pub fn client_alive_of(kind: &str) -> String {
    format!("ctrlassist/alive/client/{kind}/**")
}

/// The kind, the instance and the release a client's token says, if
/// `key` is one's.
pub fn parse_client_alive(key: &str) -> Option<(&str, &str, &str)> {
    let mut parts = key.strip_prefix("ctrlassist/alive/client/")?.split('/');
    let (kind, instance, release) = (parts.next()?, parts.next()?, parts.next()?);
    (parts.next().is_none() && is_word(kind) && is_instance(instance) && is_release(release))
        .then_some((kind, instance, release))
}

/// A client's word for its kind: lowercase letters, digits and hyphens.
fn is_word(kind: &str) -> bool {
    !kind.is_empty()
        && kind
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// A zenoh session's id as it prints: lowercase hex.
fn is_instance(instance: &str) -> bool {
    !instance.is_empty()
        && instance
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// A release as cargo writes one: digits and dots, with a pre-release
/// or a build after a hyphen or a plus. Nothing a key gives a meaning.
fn is_release(release: &str) -> bool {
    release.starts_with(|first: char| first.is_ascii_digit())
        && release
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
}

/// Liveliness token declared by a running tray's settings service, on
/// the client-mode link it serves on, which the daemon relays to its
/// other clients.
pub fn tray_alive() -> String {
    "ctrlassist/alive/tray".to_string()
}

/// The tray's notification switches, a
/// [`NotificationSettings`](crate::rpc::NotificationSettings): a cached
/// publish, by the tray.
pub fn tray_settings() -> String {
    "ctrlassist/tray/settings".to_string()
}

/// A tray rpc's key.
pub(crate) fn tray_rpc(verb: &str) -> String {
    format!("ctrlassist/rpc/tray/{verb}")
}

/// Wildcard the tray's rpc queryable is declared on.
pub fn tray_rpc_wild() -> String {
    "ctrlassist/rpc/tray/*".to_string()
}

/// Parse a [`tray_rpc`] key into its verb.
pub(crate) fn parse_tray_rpc(key: &str) -> Option<&str> {
    key.strip_prefix("ctrlassist/rpc/tray/")
}

/// The daemon's own state, a [`Daemon`](crate::payload::Daemon): a cached
/// publish.
pub fn daemon() -> String {
    "ctrlassist/daemon".to_string()
}

/// A daemon rpc's key.
pub(crate) fn daemon_rpc(verb: &str) -> String {
    format!("ctrlassist/rpc/daemon/{verb}")
}

/// Wildcard the daemon's own rpc queryable is declared on.
pub fn daemon_rpc_wild() -> String {
    "ctrlassist/rpc/daemon/*".to_string()
}

/// Parse a [`daemon_rpc`] key into its verb (the rest of `key` after the
/// family's prefix); `None` when `key` lacks that prefix.
pub(crate) fn parse_daemon_rpc(key: &str) -> Option<&str> {
    key.strip_prefix("ctrlassist/rpc/daemon/")
}

/// A pad's state, a [`Pad`](crate::payload::Pad): a cached publish.
/// `id` is [`pad_id`] of the pad's name.
pub fn pad(id: &str) -> String {
    format!("ctrlassist/pad/{id}")
}

/// Wildcard over every pad's state.
pub fn pad_wild() -> String {
    "ctrlassist/pad/*".to_string()
}

/// Parse a [`pad`] key into its id.
pub fn parse_pad(key: &str) -> Option<&str> {
    segment(key.strip_prefix("ctrlassist/pad/")?)
}

/// The key segment for the pad known as `name`. A pad's name is the
/// pad's own claim, free text that may hold anything, so it never goes
/// into a key: this is 64 bits of it, hashed (FNV-1a) and written as 16
/// hex digits. The same name always gives the same segment, so the
/// daemon and a client agree on it without asking.
pub fn pad_id(name: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// A pad's mirror, a [`Mirror`](crate::payload::Mirror): a stream,
/// published while something subscribes it and from no cache. `id` is
/// [`pad_id`] of the id of a pad a running setup has, or of
/// `virtual:<setup>/<name>` for one of a setup's virtual pads.
pub fn mirror(id: &str) -> String {
    format!("ctrlassist/mirror/{id}")
}

/// Parse a [`mirror`] key into its id.
pub fn parse_mirror(key: &str) -> Option<&str> {
    segment(key.strip_prefix("ctrlassist/mirror/")?)
}

/// An identity's state, an [`Identity`](crate::payload::Identity): a
/// cached publish. `id` is the identity's name as a profile writes it.
pub fn identity(id: &str) -> String {
    format!("ctrlassist/identity/{id}")
}

/// Wildcard over every identity's state.
pub fn identity_wild() -> String {
    "ctrlassist/identity/*".to_string()
}

/// Parse an [`identity`] key into its id.
pub fn parse_identity(key: &str) -> Option<&str> {
    segment(key.strip_prefix("ctrlassist/identity/")?)
}

/// A pad rpc's key.
pub(crate) fn pad_rpc(verb: &str) -> String {
    format!("ctrlassist/rpc/pad/{verb}")
}

/// Wildcard the pad rpcs' queryable is declared on.
pub fn pad_rpc_wild() -> String {
    "ctrlassist/rpc/pad/*".to_string()
}

/// Parse a [`pad_rpc`] key into its verb.
pub(crate) fn parse_pad_rpc(key: &str) -> Option<&str> {
    key.strip_prefix("ctrlassist/rpc/pad/")
}

/// A profile's state, a [`Profile`](crate::payload::Profile): a cached
/// publish. `name` is the profile's name, which is key-safe by rule.
pub fn profile(name: &str) -> String {
    format!("ctrlassist/profile/{name}")
}

/// Wildcard over every profile's state.
pub fn profile_wild() -> String {
    "ctrlassist/profile/*".to_string()
}

/// Parse a [`profile`] key into the profile's name.
pub fn parse_profile(key: &str) -> Option<&str> {
    segment(key.strip_prefix("ctrlassist/profile/")?)
}

/// A profile rpc's key.
pub(crate) fn profile_rpc(verb: &str) -> String {
    format!("ctrlassist/rpc/profile/{verb}")
}

/// Wildcard the profile rpcs' queryable is declared on.
pub fn profile_rpc_wild() -> String {
    "ctrlassist/rpc/profile/*".to_string()
}

/// Parse a [`profile_rpc`] key into its verb.
pub(crate) fn parse_profile_rpc(key: &str) -> Option<&str> {
    key.strip_prefix("ctrlassist/rpc/profile/")
}

/// A setup's state, a [`Setup`](crate::payload::Setup): a cached publish
/// for as long as the setup exists. `name` is the profile it runs.
pub fn setup(name: &str) -> String {
    format!("ctrlassist/setup/{name}")
}

/// Wildcard over every setup's state.
pub fn setup_wild() -> String {
    "ctrlassist/setup/*".to_string()
}

/// Parse a [`setup`] key into the setup's name.
pub fn parse_setup(key: &str) -> Option<&str> {
    segment(key.strip_prefix("ctrlassist/setup/")?)
}

/// A setup rpc's key.
pub(crate) fn setup_rpc(verb: &str) -> String {
    format!("ctrlassist/rpc/setup/{verb}")
}

/// Wildcard the setup rpcs' queryable is declared on.
pub fn setup_rpc_wild() -> String {
    "ctrlassist/rpc/setup/*".to_string()
}

/// Parse a [`setup_rpc`] key into its verb.
pub(crate) fn parse_setup_rpc(key: &str) -> Option<&str> {
    key.strip_prefix("ctrlassist/rpc/setup/")
}

/// `rest` if it is exactly one key segment.
fn segment(rest: &str) -> Option<&str> {
    (!rest.is_empty() && !rest.contains('/')).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_s_token_says_its_kind_instance_and_release_and_parses_back() {
        let key = client_alive("gui", "3f9a01", "0.6.0").unwrap();
        assert_eq!(key, "ctrlassist/alive/client/gui/3f9a01/0.6.0");
        assert_eq!(parse_client_alive(&key), Some(("gui", "3f9a01", "0.6.0")));
        assert!(key.starts_with(client_alive_of("gui").trim_end_matches("**")));
        assert!(key.starts_with(client_alive_wild().trim_end_matches("**")));
        // A kind from a later release is read all the same.
        assert_eq!(
            parse_client_alive("ctrlassist/alive/client/web/a1/1.0.0-rc.1+build"),
            Some(("web", "a1", "1.0.0-rc.1+build"))
        );
        // A release, an instance or a kind that a key would give another
        // meaning, or that isn't one, makes no key and is read from none.
        for (kind, instance, release) in [
            ("gui", "3f9a01", ""),
            ("gui", "3f9a01", "*"),
            ("gui", "3f9a01", "0.6.0/x"),
            ("gui", "3f9a01", "v0.6.0"),
            ("gui", "", "0.6.0"),
            ("gui", "3F9A01", "0.6.0"),
            ("gui", "**", "0.6.0"),
            ("", "3f9a01", "0.6.0"),
            ("GUI", "3f9a01", "0.6.0"),
        ] {
            assert_eq!(client_alive(kind, instance, release), None);
            let key = format!("ctrlassist/alive/client/{kind}/{instance}/{release}");
            assert_eq!(parse_client_alive(&key), None, "{key}");
        }
        for other in [
            "ctrlassist/alive/daemon",
            "ctrlassist/alive/client/gui/3f9a01",
            "ctrlassist/alive/client/gui/3f9a01/0.6.0/more",
        ] {
            assert_eq!(parse_client_alive(other), None, "{other}");
        }
    }

    #[test]
    fn a_mirror_s_key_is_one_pad_s_and_parses_back() {
        let id = pad_id("virtual:couch/virtual");
        let key = mirror(&id);
        assert_eq!(key, format!("ctrlassist/mirror/{id}"));
        assert_eq!(parse_mirror(&key), Some(id.as_str()));
        assert_eq!(parse_mirror(&pad(&id)), None);
        assert_eq!(parse_mirror("ctrlassist/mirror/a/b"), None);
    }

    #[test]
    fn an_rpc_key_parses_back_to_its_verb_and_matches_its_wildcard() {
        let key = daemon_rpc("info");
        assert_eq!(key, "ctrlassist/rpc/daemon/info");
        assert_eq!(parse_daemon_rpc(&key), Some("info"));
        assert_eq!(parse_daemon_rpc("ctrlassist/rpc/setup/start"), None);
        assert!(daemon_rpc_wild().starts_with("ctrlassist/rpc/daemon/"));
        assert_ne!(daemon_alive(), daemon());

        let key = tray_rpc("update");
        assert_eq!(key, "ctrlassist/rpc/tray/update");
        assert_eq!(parse_tray_rpc(&key), Some("update"));
        assert_eq!(parse_tray_rpc(&daemon_rpc("info")), None);
        assert_eq!(parse_daemon_rpc(&key), None);
        assert!(tray_rpc_wild().starts_with("ctrlassist/rpc/tray/"));
        assert_ne!(tray_alive(), tray_settings());

        let key = pad_rpc("identify");
        assert_eq!(parse_pad_rpc(&key), Some("identify"));
        assert_eq!(parse_pad_rpc(&daemon_rpc("info")), None);
        assert!(pad_rpc_wild().starts_with("ctrlassist/rpc/pad/"));

        let key = setup_rpc("start");
        assert_eq!(parse_setup_rpc(&key), Some("start"));
        assert_eq!(parse_setup_rpc(&profile_rpc("put")), None);
        assert!(setup_rpc_wild().starts_with("ctrlassist/rpc/setup/"));

        let key = profile_rpc("put");
        assert_eq!(parse_profile_rpc(&key), Some("put"));
        assert_eq!(parse_profile_rpc(&pad_rpc("forget")), None);
        assert!(profile_rpc_wild().starts_with("ctrlassist/rpc/profile/"));
    }

    #[test]
    fn a_state_key_parses_back_to_its_id() {
        let id = pad_id("address:0a:1b:2c:3d:4e:14");
        assert_eq!(parse_pad(&pad(&id)), Some(id.as_str()));
        assert_eq!(parse_pad("ctrlassist/pad/"), None);
        assert_eq!(parse_pad("ctrlassist/pad/a/b"), None);
        assert_eq!(parse_pad(&identity("xbox")), None);
        assert_eq!(parse_identity(&identity("xbox")), Some("xbox"));
        assert_eq!(parse_identity(&pad(&id)), None);
        assert!(pad(&id).starts_with(pad_wild().trim_end_matches('*')));
        assert_eq!(parse_setup(&setup("couch")), Some("couch"));
        assert_eq!(parse_setup(&profile("couch")), None);
        assert!(setup("couch").starts_with(setup_wild().trim_end_matches('*')));
        assert_eq!(parse_profile(&profile("couch")), Some("couch"));
        assert_eq!(parse_profile(&identity("xbox")), None);
        assert!(profile("couch").starts_with(profile_wild().trim_end_matches('*')));
        assert!(identity("xbox").starts_with(identity_wild().trim_end_matches('*')));
    }

    /// Whatever a pad calls itself, its key segment is 16 hex digits, the
    /// same each time, and different for a different name.
    #[test]
    fn a_pad_s_key_segment_is_safe_whatever_its_name() {
        let hostile = pad_id("model:1234:5678:a/b**/$*\u{0} pad");
        assert_eq!(hostile.len(), 16);
        assert!(hostile.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(hostile, pad_id("model:1234:5678:a/b**/$*\u{0} pad"));
        assert_ne!(pad_id("address:aa"), pad_id("address:ab"));
        // The published FNV-1a test vectors.
        assert_eq!(pad_id(""), "cbf29ce484222325");
        assert_eq!(pad_id("a"), "af63dc4c8601ec8c");
    }
}
