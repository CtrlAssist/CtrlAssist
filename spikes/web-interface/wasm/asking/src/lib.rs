//! Whether the interface model's one asking runs in a browser.
//!
//! The SDK's own `asking.rs` and `lanes.rs` are compiled here as they
//! are, with a stand-in for the one type of the model's they name. The
//! asking keeps each request under way as a task of tokio's, and a
//! browser has no runtime of tokio's to run one: this asks for one
//! thing each way a browser could try, and writes on the page what came
//! of it.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use web_spike_card::handler;

#[path = "../../../../../crates/ctrlassist/src/lanes.rs"]
#[allow(dead_code, reason = "the SDK's file, of which this uses a part")]
mod lanes;

mod interface {
    #[path = "../../../../../../crates/ctrlassist/src/interface/asking.rs"]
    #[allow(dead_code, reason = "the SDK's file, of which this uses a part")]
    pub mod asking;
    pub mod requests;
}

use interface::asking::Asking;
use interface::requests::Request;

/// Adds a line to the page.
fn say(line: &str) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    if let (Some(body), Ok(said)) = (document.body(), document.create_element("p")) {
        said.set_text_content(Some(line));
        // Appending fails only for a node that can't be a child.
        let _ = body.append_child(&said);
    }
}

/// What is asked: answered at once, with nothing to wait for.
async fn perform(request: Request) -> Request {
    request
}

#[wasm_bindgen(start)]
fn start() {
    std::panic::set_hook(Box::new(|panic| say(&format!("PANICKED: {panic}"))));
    say("1. Asked with no runtime of tokio's, as the page would:");
    // Later, so that the panic this is expected to end in takes
    // nothing else with it.
    let later = handler(|_: JsValue| with_a_runtime());
    if let Some(window) = web_sys::window() {
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&later, 100);
    }
    let mut asking: Asking<Request> = Asking::new();
    asking.ask(Request::Start("couch".to_string()), perform);
    say("asked, and nothing went wrong");
}

/// The same with a runtime made and entered, which is all a browser's
/// one thread can do with one: nothing drives it.
fn with_a_runtime() {
    say("2. Asked inside a runtime of tokio's that nothing can block on:");
    let runtime = match tokio::runtime::Builder::new_current_thread().build() {
        Ok(runtime) => runtime,
        Err(error) => return say(&format!("no runtime could be made: {error}")),
    };
    let entered = runtime.enter();
    let mut asking: Asking<Request> = Asking::new();
    asking.ask(Request::Start("couch".to_string()), perform);
    say("asked; waiting for its answer on the browser's own loop…");
    let answered = Rc::new(RefCell::new(false));
    let seen = answered.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let came = asking.answered(perform).await;
        *seen.borrow_mut() = true;
        say(&format!(
            "answered: {:?}",
            came.and_then(|answered| answered.came)
        ));
    });
    let after = handler(move |_: JsValue| {
        if !*answered.borrow() {
            say("a second on, no answer has come: the task was never run");
        }
    });
    if let Some(window) = web_sys::window() {
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&after, 1000);
    }
    // Kept, as the page would keep its own for as long as it is open.
    std::mem::forget(entered);
    std::mem::forget(runtime);
}
