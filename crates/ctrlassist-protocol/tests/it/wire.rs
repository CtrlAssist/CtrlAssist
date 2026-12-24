//! Tests of the rpc table over a real zenoh link: a stand-in daemon on
//! a temporary socket, and a client that calls it.

use std::path::PathBuf;

use ctrlassist_protocol::caller::{Caller, RpcError};
use ctrlassist_protocol::endpoint::daemon;
use ctrlassist_protocol::error::{ErrorCode, WireError};
use ctrlassist_protocol::rpc::ServiceInfo;
use ctrlassist_protocol::{VERSION, bootstrap, is_compatible};
use tempfile::TempDir;
use zenoh::Session;

/// Returns a socket path short enough for the kernel's limit, which a
/// path under the build tree may not be.
fn socket() -> (TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    (dir, socket)
}

/// Runs a stand-in daemon that answers `info` with `answer`.
async fn serve(
    socket: &std::path::Path,
    answer: fn() -> Result<ServiceInfo, WireError>,
) -> Session {
    let server = zenoh::open(bootstrap::router_config(socket).unwrap())
        .await
        .unwrap();
    let queryable = server
        .declare_queryable(daemon::Incoming::wild())
        .await
        .unwrap();
    tokio::spawn(async move {
        while let Ok(query) = queryable.recv_async().await {
            match daemon::Incoming::receive(query).await {
                Some(((), daemon::Incoming::Info((), responder))) => {
                    responder.answer(answer()).await;
                }
                Some(((), daemon::Incoming::Reload((), responder))) => {
                    responder
                        .ok(&ctrlassist_protocol::rpc::ReloadReport::default())
                        .await;
                }
                Some(((), daemon::Incoming::Host((), responder))) => {
                    responder
                        .err(&WireError::internal("this stand-in reports no host"))
                        .await;
                }
                // Already refused, with a typed error.
                None => {}
            }
        }
    });
    server
}

fn this_version() -> Result<ServiceInfo, WireError> {
    Ok(ServiceInfo {
        version: VERSION.to_string(),
        keys: Vec::new(),
        config: String::new(),
    })
}

/// Returns the refusal that a raw query on `key` gets, for requests
/// that no typed call can make.
async fn refusal(client: &Session, key: &str, body: &str) -> WireError {
    let replies = client.get(key).payload(body.to_string()).await.unwrap();
    let reply = replies.recv_async().await.unwrap();
    let error = reply.result().unwrap_err();
    serde_json::from_slice(&error.payload().to_bytes()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_asks_the_daemon_its_version_and_finds_it_compatible() {
    let (_dir, socket) = socket();
    let _server = serve(&socket, this_version).await;
    let client = zenoh::open(bootstrap::client_config(&socket).unwrap())
        .await
        .unwrap();
    let caller = Caller::new(client);
    let info = caller.call::<daemon::Info>(&(), &()).await.unwrap();
    assert_eq!(info.version, VERSION);
    assert!(is_compatible(VERSION, &info.version));
    // A second call reuses the declared querier.
    assert_eq!(caller.call::<daemon::Info>(&(), &()).await.unwrap(), info);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_arrives_as_the_typed_error_the_daemon_sent() {
    let (_dir, socket) = socket();
    let _server = serve(&socket, || Err(WireError::internal("the stand-in refuses"))).await;
    let client = zenoh::open(bootstrap::client_config(&socket).unwrap())
        .await
        .unwrap();
    let error = Caller::new(client)
        .call::<daemon::Info>(&(), &())
        .await
        .unwrap_err();
    match &error {
        RpcError::Service(refusal) => {
            assert_eq!(refusal.code, ErrorCode::Internal);
            assert_eq!(refusal.message, "the stand-in refuses");
        }
        other => unreachable!("expected the daemon's refusal, got {other:?}"),
    }
    assert_eq!(error.to_string(), "the stand-in refuses (internal)");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_the_table_does_not_hold_is_refused_before_any_handler() {
    let (_dir, socket) = socket();
    let _server = serve(&socket, this_version).await;
    let client = zenoh::open(bootstrap::client_config(&socket).unwrap())
        .await
        .unwrap();

    let unknown = refusal(&client, "ctrlassist/rpc/daemon/nonsense", "").await;
    assert_eq!(unknown.code, ErrorCode::UnknownRpc);
    assert_eq!(unknown.message, "no such rpc: nonsense");

    // `info` takes no body; one that isn't JSON at all is a bad request.
    let garbled = refusal(&client, "ctrlassist/rpc/daemon/info", "{ not json").await;
    assert_eq!(garbled.code, ErrorCode::BadRequest);
}

/// Checks how a call waits for a matching service. A call made when
/// nothing can answer it fails as unavailable, after the service has
/// been given a moment to be found. A call made once the service has
/// declared its rpcs is answered. The service here is another client's,
/// as the tray's is, and the router relays it.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_waits_for_its_service_and_is_answered_once_it_is_there() {
    let (_dir, socket) = socket();
    let _router = zenoh::open(bootstrap::router_config(&socket).unwrap())
        .await
        .unwrap();
    let client = zenoh::open(bootstrap::client_config(&socket).unwrap())
        .await
        .unwrap();
    let caller = Caller::new(client);
    match caller.call::<daemon::Info>(&(), &()).await {
        Err(RpcError::Unavailable { key }) => assert_eq!(key, "ctrlassist/rpc/daemon/info"),
        other => unreachable!("expected no service to be found, got {other:?}"),
    }

    let serving = zenoh::open(bootstrap::client_config(&socket).unwrap())
        .await
        .unwrap();
    let queryable = serving
        .declare_queryable(daemon::Incoming::wild())
        .await
        .unwrap();
    tokio::spawn(async move {
        while let Ok(query) = queryable.recv_async().await {
            if let Some(((), daemon::Incoming::Info((), responder))) =
                daemon::Incoming::receive(query).await
            {
                responder.answer(this_version()).await;
            }
        }
    });
    assert_eq!(
        caller.call::<daemon::Info>(&(), &()).await.unwrap().version,
        VERSION
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_one_shot_client_fails_at_once_when_no_daemon_is_listening() {
    let (_dir, socket) = socket();
    assert!(
        zenoh::open(bootstrap::client_config(&socket).unwrap())
            .await
            .is_err()
    );
}

/// Runs a stand-in daemon that handles each query to it with `handle`,
/// for the ways a real one can misbehave.
async fn misbehave<F, Fut>(socket: &std::path::Path, handle: F) -> Session
where
    F: Fn(zenoh::query::Query) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send,
{
    let server = zenoh::open(bootstrap::router_config(socket).unwrap())
        .await
        .unwrap();
    let queryable = server
        .declare_queryable(daemon::Incoming::wild())
        .await
        .unwrap();
    tokio::spawn(async move {
        while let Ok(query) = queryable.recv_async().await {
            handle(query).await;
        }
    });
    server
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_drops_a_request_unanswered_is_reported_as_no_reply() {
    let (_dir, socket) = socket();
    // The typed responder is dropped without answering. The daemon logs
    // that, and the caller's query ends with no reply.
    let _server = misbehave(&socket, |query| async move {
        let received = daemon::Incoming::receive(query).await;
        assert!(format!("{received:?}").contains("ctrlassist/rpc/daemon/info"));
        drop(received);
    })
    .await;
    let client = zenoh::open(bootstrap::client_config(&socket).unwrap())
        .await
        .unwrap();
    let error = Caller::new(client)
        .call::<daemon::Info>(&(), &())
        .await
        .unwrap_err();
    assert!(matches!(error, RpcError::NoReply { .. }), "{error:?}");
    assert_eq!(
        error.to_string(),
        "the service dropped rpc ctrlassist/rpc/daemon/info without a reply"
    );
    assert!(std::error::Error::source(&error).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reply_or_a_refusal_of_the_wrong_shape_is_reported_as_undecodable() {
    let (_dir, socket) = socket();
    let _server = misbehave(&socket, |query| async move {
        let key = query.key_expr().clone().into_owned();
        // First a reply that isn't a `ServiceInfo`, then a refusal that
        // isn't a `WireError`.
        static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
            query.reply(key, r#"{"not":"service info"}"#).await.unwrap();
        } else {
            query.reply_err("some other daemon's words").await.unwrap();
        }
    })
    .await;
    let client = zenoh::open(bootstrap::client_config(&socket).unwrap())
        .await
        .unwrap();
    let caller = Caller::new(client);
    for _ in 0..2 {
        let error = caller.call::<daemon::Info>(&(), &()).await.unwrap_err();
        assert!(matches!(error, RpcError::Undecodable { .. }), "{error:?}");
        assert_eq!(
            error.to_string(),
            "the reply to rpc ctrlassist/rpc/daemon/info couldn't be decoded"
        );
        assert!(std::error::Error::source(&error).is_some());
    }
}

#[test]
fn every_way_a_call_can_fail_says_which_rpc_and_how() {
    let key = || "ctrlassist/rpc/daemon/info".to_string();
    let said = |error: RpcError| error.to_string();
    assert_eq!(
        said(RpcError::Unavailable { key: key() }),
        "no rpc service for ctrlassist/rpc/daemon/info within 2s"
    );
    assert_eq!(
        said(RpcError::Timeout { key: key() }),
        "rpc ctrlassist/rpc/daemon/info wasn't answered in time"
    );
    let transport = RpcError::Transport {
        key: key(),
        source: "the link is gone".into(),
    };
    assert!(std::error::Error::source(&transport).is_some());
    assert_eq!(
        said(transport),
        "the zenoh session failed rpc ctrlassist/rpc/daemon/info"
    );
    let refused = RpcError::Service(WireError::bad_request("no"));
    assert!(std::error::Error::source(&refused).is_none());
}

#[test]
fn the_daemon_s_socket_is_in_the_user_s_runtime_directory() {
    // This holds whatever environment the test runs in: the socket is
    // under the runtime directory if there is one, and there is no
    // default path otherwise.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|directory| directory.is_absolute());
    match (bootstrap::default_socket_path(), runtime) {
        (Ok(path), Some(runtime)) => {
            assert_eq!(path, runtime.join("ctrlassist/zenoh.sock"));
        }
        (Err(error), None) => {
            assert!(error.to_string().contains("XDG_RUNTIME_DIR"), "{error}");
        }
        (found, runtime) => unreachable!("{found:?} with the runtime directory {runtime:?}"),
    }
    // A path that zenoh can't name is refused with a typed error that
    // says so.
    use std::os::unix::ffi::OsStrExt;
    let odd = std::path::Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff.sock"));
    let error = bootstrap::router_config(odd).unwrap_err();
    assert!(error.to_string().contains("isn't valid UTF-8"), "{error}");
    assert!(std::error::Error::source(&error).is_none());
}
