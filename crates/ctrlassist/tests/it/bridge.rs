//! The bridge's own end, spoken to by hand: what a page's frames ask is
//! passed on to a daemon, and the page is told what a client's own
//! connection would tell it.

use std::time::Duration;

use ctrlassist::DaemonClient;
use ctrlassist::bridge::{self, FromBridge, FromPage, Outcome};
use ctrlassist_protocol::endpoint::{Rpc, daemon};
use ctrlassist_protocol::{VERSION, keys};
use futures_util::stream;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::client::socket;
use crate::fake::FakeDaemon;

/// A page, as the bridge sees one: what it asks, and what it is told.
struct Page {
    ask: mpsc::UnboundedSender<FromPage>,
    told: mpsc::UnboundedReceiver<FromBridge>,
}

impl Page {
    /// Has the bridge serve a page on `client`.
    fn served_on(client: DaemonClient) -> Self {
        let (ask, mut asked) = mpsc::unbounded_channel();
        let (say, told) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let frames = stream::poll_fn(move |context| asked.poll_recv(context));
            bridge::serve(&client, frames, say).await;
        });
        Self { ask, told }
    }

    fn ask(&self, frame: FromPage) {
        self.ask.send(frame).unwrap();
    }

    /// The next frame `wanted` picks, whatever else is said before it.
    async fn told<T>(&mut self, mut wanted: impl FnMut(&FromBridge) -> Option<T>) -> T {
        let next = async {
            loop {
                let frame = self.told.recv().await.expect("the bridge serves the page");
                if let Some(found) = wanted(&frame) {
                    return found;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(20), next)
            .await
            .expect("the bridge never said it")
    }

    /// The next sample of the subscription `of`.
    async fn sample(&mut self, of: u64) -> (String, Option<Value>) {
        self.told(|frame| match frame {
            FromBridge::Sample { id, key, body } if *id == of => Some((key.clone(), body.clone())),
            _ => None,
        })
        .await
    }

    /// How the call `of` ended.
    async fn replied(&mut self, of: u64) -> Outcome {
        self.told(|frame| match frame {
            FromBridge::Replied { id, outcome } if *id == of => Some(outcome.clone()),
            _ => None,
        })
        .await
    }

    /// The next whole set of tokens.
    async fn tokens(&mut self) -> Vec<String> {
        self.told(|frame| match frame {
            FromBridge::Tokens {
                keys: Some(keys), ..
            } => Some(keys.clone()),
            _ => None,
        })
        .await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_s_frames_are_passed_on_and_it_is_told_what_a_client_is() {
    let (_dir, socket) = socket();
    let mut daemon = FakeDaemon::start(&socket, VERSION).await;
    daemon.put(&keys::daemon(), &json!({ "said": 1 })).await;
    let mut page = Page::served_on(DaemonClient::connect(&socket).unwrap());

    // It is told of the session, the tokens on it and its link.
    let session = page
        .told(|frame| match frame {
            FromBridge::Connected { session } => Some(session.clone()),
            _ => None,
        })
        .await;
    assert!(page.tokens().await.contains(&keys::daemon_alive()));
    let lost = page
        .told(|frame| match frame {
            FromBridge::Link { lost, .. } => Some(*lost),
            _ => None,
        })
        .await;
    assert!(!lost);

    // A call is made by its key, and its reply comes as it is.
    page.ask(FromPage::Call {
        id: 1,
        session: session.clone(),
        key: daemon::Info::key(&()),
        body: Value::Null,
        untimed: false,
        reissue: true,
    });
    let Outcome::Answered(info) = page.replied(1).await else {
        panic!("the daemon's info wasn't answered");
    };
    assert_eq!(info["version"], VERSION);

    // A subscription begins with what was published before it, and
    // goes on with each put and delete.
    page.ask(FromPage::Subscribe {
        id: 2,
        session: session.clone(),
        key: keys::daemon(),
        from_start: true,
    });
    assert_eq!(
        page.sample(2).await,
        (keys::daemon(), Some(json!({ "said": 1 })))
    );
    daemon.put(&keys::daemon(), &json!({ "said": 2 })).await;
    assert_eq!(page.sample(2).await.1, Some(json!({ "said": 2 })));
    daemon.delete(&keys::daemon()).await;
    assert_eq!(page.sample(2).await.1, None);

    // A token of the page's own is among the tokens while it is held.
    let own = keys::client_alive("tui", &session, VERSION).unwrap();
    page.ask(FromPage::Token {
        id: 3,
        session: session.clone(),
        key: own.clone(),
    });
    while !page.tokens().await.contains(&own) {}
    page.ask(FromPage::Drop { id: 3 });
    while page.tokens().await.contains(&own) {}

    // What isn't under the root, or is asked on a session that has
    // gone, is not done, and says so.
    page.ask(FromPage::Call {
        id: 4,
        session: session.clone(),
        key: "elsewhere/rpc".to_string(),
        body: Value::Null,
        untimed: false,
        reissue: false,
    });
    assert!(matches!(page.replied(4).await, Outcome::Failed(_)));
    page.ask(FromPage::Subscribe {
        id: 5,
        session: "another".to_string(),
        key: keys::daemon(),
        from_start: false,
    });
    page.told(|frame| matches!(frame, FromBridge::Undeclared { id: 5, .. }).then_some(()))
        .await;

    // The daemon gone, its token goes from what the page is told.
    daemon.stop().await;
    page.told(|frame| match frame {
        FromBridge::Tokens {
            keys: Some(keys), ..
        } if !keys.contains(&keys::daemon_alive()) => Some(()),
        FromBridge::Connecting | FromBridge::NoDaemon => Some(()),
        _ => None,
    })
    .await;
}
