//! Builders and parsers for the zenoh key expressions. Each family of
//! keys has one function that builds it, so its literal form exists in
//! exactly one place.

/// Returns the wildcard over every liveliness token: the daemon's, and
/// those its clients declare through it.
pub fn alive_wild() -> String {
    "ctrlassist/alive/**".to_string()
}

/// Returns the key of the liveliness token a running daemon declares.
pub fn daemon_alive() -> String {
    "ctrlassist/alive/daemon".to_string()
}

/// Returns the key of one running client's liveliness token, or `None`
/// if any of the three parts couldn't be used as a key segment and
/// parsed back.
///
/// `kind` is the client's word for what it is, `instance` is the id of
/// the zenoh session that declares the token, and `version` is the
/// client's version. A client is listed for as long as its token is
/// present, and the token's key is all that is known of the client.
pub fn client_alive(kind: &str, instance: &str, version: &str) -> Option<String> {
    (is_kind(kind) && is_instance(instance) && is_version(version))
        .then(|| format!("ctrlassist/alive/client/{kind}/{instance}/{version}"))
}

/// Returns the wildcard over the liveliness tokens of every running
/// client of `kind`.
pub fn client_alive_of(kind: &str) -> String {
    format!("ctrlassist/alive/client/{kind}/**")
}

/// Parses a [`client_alive`] key into the client's kind, instance and
/// version. Returns `None` if `key` isn't a client's token.
pub fn parse_client_alive(key: &str) -> Option<(&str, &str, &str)> {
    let mut parts = key.strip_prefix("ctrlassist/alive/client/")?.split('/');
    let (kind, instance, version) = (parts.next()?, parts.next()?, parts.next()?);
    (parts.next().is_none() && is_kind(kind) && is_instance(instance) && is_version(version))
        .then_some((kind, instance, version))
}

/// Returns whether `kind` is a valid word for a client's kind:
/// lowercase letters, digits and hyphens.
fn is_kind(kind: &str) -> bool {
    !kind.is_empty()
        && kind
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Returns whether `instance` has the form of a zenoh session's id as
/// printed: lowercase hex.
fn is_instance(instance: &str) -> bool {
    !instance.is_empty()
        && instance
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Returns whether `version` could be a version as cargo writes one:
/// it starts with a digit and holds only ASCII letters and digits, dots,
/// hyphens and pluses. It isn't a full check of the format. None of
/// these characters has a meaning in a key expression.
fn is_version(version: &str) -> bool {
    version.starts_with(|first: char| first.is_ascii_digit())
        && version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
}

/// Returns the key of the tray's notification switches, a
/// [`NotificationSettings`](crate::rpc::NotificationSettings). The tray
/// publishes it from a cache.
pub fn tray_settings() -> String {
    "ctrlassist/tray/settings".to_string()
}

/// Returns the key of a tray rpc.
pub(crate) fn tray_rpc(verb: &str) -> String {
    format!("ctrlassist/rpc/tray/{verb}")
}

/// Returns the wildcard the tray's rpc queryable is declared on.
pub fn tray_rpc_wild() -> String {
    "ctrlassist/rpc/tray/*".to_string()
}

/// Parses a [`tray_rpc`] key into its verb.
pub(crate) fn parse_tray_rpc(key: &str) -> Option<&str> {
    key.strip_prefix("ctrlassist/rpc/tray/")
}

/// Returns the key of the daemon's own state, a
/// [`Daemon`](crate::payload::Daemon), published from a cache.
pub fn daemon() -> String {
    "ctrlassist/daemon".to_string()
}

/// Returns the key of a daemon rpc.
pub(crate) fn daemon_rpc(verb: &str) -> String {
    format!("ctrlassist/rpc/daemon/{verb}")
}

/// Returns the wildcard the queryable for the daemon's own rpcs is
/// declared on.
pub fn daemon_rpc_wild() -> String {
    "ctrlassist/rpc/daemon/*".to_string()
}

/// Parses a [`daemon_rpc`] key into its verb, which is the rest of
/// `key` after the family's prefix. Returns `None` if `key` lacks that
/// prefix.
pub(crate) fn parse_daemon_rpc(key: &str) -> Option<&str> {
    key.strip_prefix("ctrlassist/rpc/daemon/")
}

/// Returns the key of a pad's state, a [`Pad`](crate::payload::Pad),
/// published from a cache. `id` is the [`pad_id`] of the pad's id.
pub fn pad(id: &str) -> String {
    format!("ctrlassist/pad/{id}")
}

/// Returns the wildcard over every pad's state.
pub fn pad_wild() -> String {
    "ctrlassist/pad/*".to_string()
}

/// Parses a [`pad`] key into the pad's key segment.
pub fn parse_pad(key: &str) -> Option<&str> {
    segment(key.strip_prefix("ctrlassist/pad/")?)
}

/// Returns the key segment for the pad `id`: a 64-bit hash (FNV-1a) of
/// the id, written as 16 hex digits.
///
/// An id can hold text the pad itself gives, which may contain
/// anything, so the id never goes into a key as it is. The same id
/// always gives the same segment, so the daemon and a client agree on
/// it without asking each other.
pub fn pad_id(id: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Returns the key of a pad's mirror, a stream of
/// [`PadSnapshot`](crate::payload::PadSnapshot)s. It is published only
/// while something subscribes to it, and never from a cache.
///
/// `id` is the [`pad_id`] of the id of a pad that a running setup has,
/// or of `virtual:<setup>/<name>` for one of a setup's virtual pads.
pub fn mirror(id: &str) -> String {
    format!("ctrlassist/mirror/{id}")
}

/// Parses a [`mirror`] key into the pad's key segment.
pub fn parse_mirror(key: &str) -> Option<&str> {
    segment(key.strip_prefix("ctrlassist/mirror/")?)
}

/// Returns the key of an identity's state, an
/// [`Identity`](crate::payload::Identity), published from a cache. `id`
/// is the identity's name as a profile writes it.
pub fn identity(id: &str) -> String {
    format!("ctrlassist/identity/{id}")
}

/// Returns the wildcard over every identity's state.
pub fn identity_wild() -> String {
    "ctrlassist/identity/*".to_string()
}

/// Parses an [`identity`] key into its id.
pub fn parse_identity(key: &str) -> Option<&str> {
    segment(key.strip_prefix("ctrlassist/identity/")?)
}

/// Returns the key of a pad rpc.
pub(crate) fn pad_rpc(verb: &str) -> String {
    format!("ctrlassist/rpc/pad/{verb}")
}

/// Returns the wildcard the pad rpcs' queryable is declared on.
pub fn pad_rpc_wild() -> String {
    "ctrlassist/rpc/pad/*".to_string()
}

/// Parses a [`pad_rpc`] key into its verb.
pub(crate) fn parse_pad_rpc(key: &str) -> Option<&str> {
    key.strip_prefix("ctrlassist/rpc/pad/")
}

/// Returns the key of a profile's state, a
/// [`Profile`](crate::payload::Profile), published from a cache. `name`
/// is the profile's name, which the rules for names make safe to use in
/// a key.
pub fn profile(name: &str) -> String {
    format!("ctrlassist/profile/{name}")
}

/// Returns the wildcard over every profile's state.
pub fn profile_wild() -> String {
    "ctrlassist/profile/*".to_string()
}

/// Parses a [`profile`] key into the profile's name.
pub fn parse_profile(key: &str) -> Option<&str> {
    segment(key.strip_prefix("ctrlassist/profile/")?)
}

/// Returns the key of a profile rpc.
pub(crate) fn profile_rpc(verb: &str) -> String {
    format!("ctrlassist/rpc/profile/{verb}")
}

/// Returns the wildcard the profile rpcs' queryable is declared on.
pub fn profile_rpc_wild() -> String {
    "ctrlassist/rpc/profile/*".to_string()
}

/// Parses a [`profile_rpc`] key into its verb.
pub(crate) fn parse_profile_rpc(key: &str) -> Option<&str> {
    key.strip_prefix("ctrlassist/rpc/profile/")
}

/// Returns the key of a setup's state, a
/// [`Setup`](crate::payload::Setup), published from a cache for as long
/// as the setup exists. `name` is the name of the profile it runs.
pub fn setup(name: &str) -> String {
    format!("ctrlassist/setup/{name}")
}

/// Returns the wildcard over every setup's state.
pub fn setup_wild() -> String {
    "ctrlassist/setup/*".to_string()
}

/// Parses a [`setup`] key into the setup's name.
pub fn parse_setup(key: &str) -> Option<&str> {
    segment(key.strip_prefix("ctrlassist/setup/")?)
}

/// Returns the key of a setup rpc.
pub(crate) fn setup_rpc(verb: &str) -> String {
    format!("ctrlassist/rpc/setup/{verb}")
}

/// Returns the wildcard the setup rpcs' queryable is declared on.
pub fn setup_rpc_wild() -> String {
    "ctrlassist/rpc/setup/*".to_string()
}

/// Parses a [`setup_rpc`] key into its verb.
pub(crate) fn parse_setup_rpc(key: &str) -> Option<&str> {
    key.strip_prefix("ctrlassist/rpc/setup/")
}

/// Returns `rest` if it is exactly one key segment.
fn segment(rest: &str) -> Option<&str> {
    (!rest.is_empty() && !rest.contains('/')).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_s_token_says_its_kind_instance_and_version_and_parses_back() {
        let key = client_alive("gui", "3f9a01", "0.6.0").unwrap();
        assert_eq!(key, "ctrlassist/alive/client/gui/3f9a01/0.6.0");
        assert_eq!(parse_client_alive(&key), Some(("gui", "3f9a01", "0.6.0")));
        assert!(key.starts_with(client_alive_of("gui").trim_end_matches("**")));
        assert!(key.starts_with(alive_wild().trim_end_matches("**")));
        // A kind from a later release is still parsed.
        assert_eq!(
            parse_client_alive("ctrlassist/alive/client/web/a1/1.0.0-rc.1+build"),
            Some(("web", "a1", "1.0.0-rc.1+build"))
        );
        // A kind, an instance or a version that isn't valid, or that
        // would give a key another meaning, makes no key and is parsed
        // from none.
        for (kind, instance, version) in [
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
            assert_eq!(client_alive(kind, instance, version), None);
            let key = format!("ctrlassist/alive/client/{kind}/{instance}/{version}");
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

    /// Checks that a pad's key segment is 16 hex digits whatever the
    /// pad calls itself, the same each time, and different for a
    /// different name.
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
