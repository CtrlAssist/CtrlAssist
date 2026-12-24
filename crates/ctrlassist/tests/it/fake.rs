//! A stand-in daemon built from the protocol's `serve` dispatch, as a
//! third party might mock one: it listens on a socket, holds its
//! liveliness token, answers `info` with a chosen version, and publishes
//! whatever keys a test puts, through cached publishers configured like
//! the real daemon's, listing them in its `info` reply.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ctrlassist_protocol::endpoint::daemon;
use ctrlassist_protocol::keys;
use serde_json::Value;
use tokio::task::JoinHandle;
use zenoh::Session;
use zenoh::liveliness::LivelinessToken;
use zenoh_ext::{AdvancedPublisher, AdvancedPublisherBuilderExt, CacheConfig, MissDetectionConfig};

/// A running fake daemon. Its publishers live as long as it does.
pub(crate) struct FakeDaemon {
    session: Session,
    token: LivelinessToken,
    serve: JoinHandle<()>,
    publishers: HashMap<String, AdvancedPublisher<'static>>,
    /// The keys the `info` reply lists.
    listed: Arc<Mutex<BTreeSet<String>>>,
}

/// Answers `info` on `session` with `version` and the `listed` keys.
pub(crate) async fn answer_info(
    session: &Session,
    version: &str,
    listed: &Arc<Mutex<BTreeSet<String>>>,
) -> JoinHandle<()> {
    let version = Arc::new(Mutex::new(version.to_string()));
    answer_info_from(session, &version, listed).await
}

/// Answers `info` on `session` with whatever `version` holds when
/// asked, and with the `listed` keys.
pub(crate) async fn answer_info_from(
    session: &Session,
    version: &Arc<Mutex<String>>,
    listed: &Arc<Mutex<BTreeSet<String>>>,
) -> JoinHandle<()> {
    let queryable = session
        .declare_queryable(keys::daemon_rpc_wild())
        .await
        .unwrap();
    let version = Arc::clone(version);
    let listed = Arc::clone(listed);
    tokio::spawn(async move {
        while let Ok(query) = queryable.recv_async().await {
            if let Some(((), daemon::Incoming::Info((), responder))) =
                daemon::Incoming::receive(query).await
            {
                let info = ctrlassist::ServiceInfo {
                    version: version.lock().unwrap().clone(),
                    keys: listed.lock().unwrap().iter().cloned().collect(),
                    config: String::new(),
                };
                responder.ok(&info).await;
            }
        }
    })
}

impl FakeDaemon {
    /// Starts a fake daemon on `socket` that reports `version`.
    pub(crate) async fn start(socket: &Path, version: &str) -> Self {
        let session = zenoh::open(ctrlassist_protocol::bootstrap::router_config(socket).unwrap())
            .await
            .unwrap();
        let listed = Arc::new(Mutex::new(BTreeSet::new()));
        let serve = answer_info(&session, version, &listed).await;
        let token = session
            .liveliness()
            .declare_token(keys::daemon_alive())
            .await
            .unwrap();
        Self {
            session,
            token,
            serve,
            publishers: HashMap::new(),
            listed,
        }
    }

    /// Returns the number of sessions its clients have open to it.
    pub(crate) async fn sessions(&self) -> usize {
        self.session.info().transports().await.count()
    }

    /// Publishes `body` on `key`, declaring its publisher on first use.
    pub(crate) async fn put(&mut self, key: &str, body: &Value) {
        if !self.publishers.contains_key(key) {
            let publisher = self
                .session
                .declare_publisher(key.to_string())
                .cache(CacheConfig::default().max_samples(1))
                .sample_miss_detection(
                    MissDetectionConfig::default().sporadic_heartbeat(Duration::from_millis(500)),
                )
                .publisher_detection()
                .await
                .unwrap();
            self.publishers.insert(key.to_string(), publisher);
            self.listed.lock().unwrap().insert(key.to_string());
        }
        self.publishers[key]
            .put(serde_json::to_vec(body).unwrap())
            .await
            .unwrap();
    }

    /// Deletes `key` through its publisher, then drops the publisher,
    /// as the real daemon does.
    pub(crate) async fn delete(&mut self, key: &str) {
        let publisher = self.publishers.remove(key).unwrap();
        self.listed.lock().unwrap().remove(key);
        publisher.delete().await.unwrap();
    }

    /// Lists `key` in the `info` reply without publishing it, like a
    /// key the daemon published and then deleted after the reply.
    pub(crate) fn list_unpublished(&self, key: &str) {
        self.listed.lock().unwrap().insert(key.to_string());
    }

    /// Stops the daemon. The token, the rpcs and the publishers end
    /// with the session.
    pub(crate) async fn stop(self) {
        self.serve.abort();
        drop(self.publishers);
        drop(self.token);
        self.session.close().await.unwrap();
    }
}
