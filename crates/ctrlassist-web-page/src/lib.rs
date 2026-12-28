//! The web interface's page, as a browser runs it: the settings window,
//! painted on the page's canvas.
//!
//! It makes the SDK's own client of the daemon, carried by the bridge
//! over a WebSocket to where the page came from, and hands it to the
//! window's driver (`ctrlassist-gui-app`), which is the same code the
//! window runs on a desktop with a browser's side under it.

#[cfg(target_family = "wasm")]
mod page {
    use ctrlassist::DaemonClient;
    use wasm_bindgen::prelude::*;

    /// Starts the page, once the browser has loaded it.
    ///
    /// # Errors
    ///
    /// Fails, with what the browser's console then shows, if the page
    /// has no address to reach the service by or no canvas to draw on.
    #[wasm_bindgen(start)]
    fn start() -> Result<(), JsError> {
        let window = web_sys::window().ok_or_else(|| JsError::new("the page has no window"))?;
        let host = window
            .location()
            .host()
            .map_err(|_| JsError::new("the page has no address"))?;
        let states = ctrlassist_bridge::web::connect(format!("ws://{host}/bridge"));
        ctrlassist_gui::run(DaemonClient::with_states(states))
            .map_err(|error| JsError::new(&error.to_string()))
    }
}
