//! The interface model's requests, asked of a daemon with no pads: each
//! reaches the daemon, and what comes of it is said.

use ctrlassist::interface::{Outcome, Request, perform};

use crate::client::{socket, start_daemon_taking};
use crate::setups::hydrated;

const COUCH: &str =
    "mode = \"priority\"\nprimary = \"model:1209:0001\"\nassist = \"model:1209:0002\"\n";

fn put(name: &str, toml: &str, identify: Option<&str>) -> Request {
    Request::Put {
        name: name.to_string(),
        toml: toml.to_string(),
        identify: identify.map(str::to_string),
    }
}

fn copy(from: &str, to: &str, rename: bool) -> Request {
    let (from, to, toml) = (from.to_string(), to.to_string(), COUCH.to_string());
    if rename {
        Request::Rename { from, to, toml }
    } else {
        Request::Copy { from, to, toml }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_request_is_asked_of_the_daemon_and_says_what_came_of_it() {
    let (_dir, socket) = socket();
    let daemon = start_daemon_taking(&socket, false).await;
    let client = hydrated(&socket).await;
    let ask = async |request: Request| perform(&client, &request).await;

    // A profile is kept, with nothing running it to take it up; the pad
    // a pick named isn't there to be identified, which is no failure.
    assert!(matches!(
        ask(put("couch", COUCH, None)).await,
        Outcome::Done
    ));
    assert!(matches!(
        ask(put("couch", COUCH, Some("address:00:00:00:00:00:00"))).await,
        Outcome::Done
    ));
    assert!(ask(put("couch", "mode = 3\n", None)).await.is_refused());

    // Copied, renamed, and a rename whose old name isn't kept: the new
    // one is, and that is said apart from a refusal.
    assert!(matches!(
        ask(copy("couch", "den", false)).await,
        Outcome::Done
    ));
    assert!(matches!(
        ask(copy("den", "loft", true)).await,
        Outcome::Done
    ));
    let half = ask(copy("gone", "attic", true)).await;
    assert!(matches!(half, Outcome::HalfRenamed(_)), "{half:?}");
    assert!(!half.is_refused());
    assert!(ask(copy("couch", "Not A Name", true)).await.is_refused());
    assert!(ask(copy("couch", "Not A Name", false)).await.is_refused());
    assert!(matches!(
        ask(Request::Delete("loft".to_string())).await,
        Outcome::Done
    ));
    assert!(ask(Request::Delete("loft".to_string())).await.is_refused());
    let read = ask(Request::Reload).await;
    assert!(matches!(read, Outcome::Reloaded(_)), "{read:?}");

    // Nothing runs, and no such pad is known: each is refused by the
    // daemon, and says so.
    let nothing = "nothing".to_string();
    for request in [
        Request::Start(nothing.clone()),
        Request::Stop(nothing.clone()),
        Request::Update(nothing.clone()),
        Request::Cost(nothing.clone()),
        Request::Select {
            setup: nothing.clone(),
            node: "mux".to_string(),
            choice: "assist".to_string(),
        },
        Request::Identify("address:00:00:00:00:00:00".to_string()),
    ] {
        let outcome = ask(request.clone()).await;
        assert!(outcome.is_refused(), "{request:?}: {outcome:?}");
    }
    // A pad the daemon never knew is forgotten already, or refused:
    // either way it answers.
    let forgotten = ask(Request::Forget("address:00:00:00:00:00:00".to_string())).await;
    assert!(
        matches!(forgotten, Outcome::Done | Outcome::Refused(_)),
        "{forgotten:?}"
    );
    daemon.stop().await;
}
