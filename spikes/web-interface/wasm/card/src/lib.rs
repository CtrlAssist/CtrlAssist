//! A pad's live card painted on a canvas: `pad.js` again, in Rust. And
//! the two things each program in the browser needs to talk to the
//! service.

use std::f64::consts::TAU;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::convert::FromWasmAbi;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

/// A closure handed to the browser, which keeps it for as long as what
/// it was given to.
pub fn handler<E: FromWasmAbi + 'static>(run: impl FnMut(E) + 'static) -> js_sys::Function {
    Closure::<dyn FnMut(E)>::new(run)
        .into_js_value()
        .unchecked_into()
}

/// The address the page came from, which its sockets go back to.
pub fn host() -> String {
    web_sys::window()
        .and_then(|window| window.location().host().ok())
        .unwrap_or_default()
}

/// What of a pad's state the card draws, read from the service's JSON.
#[derive(Clone, PartialEq, serde::Deserialize)]
pub struct State {
    pub left: [f64; 2],
    pub right: [f64; 2],
    pub triggers: [f64; 2],
    pub buttons: Vec<String>,
}

const RIM: &str = "#888";
const ON: &str = "#a78bfa";
const HELD: &str = "#4ade80";

/// Where each button is drawn, by the name its state gives it.
const BUTTONS: [(&str, f64, f64); 13] = [
    ("south", 250., 120.),
    ("east", 270., 100.),
    ("north", 250., 80.),
    ("west", 230., 100.),
    ("left-bumper", 70., 30.),
    ("right-bumper", 250., 30.),
    ("select", 140., 70.),
    ("start", 180., 70.),
    ("mode", 160., 55.),
    ("dpad-up", 70., 85.),
    ("dpad-down", 70., 115.),
    ("dpad-left", 55., 100.),
    ("dpad-right", 85., 100.),
];

/// Paints a state: the triggers as bars, the sticks as a ring and a dot
/// each, the buttons as circles filled while held.
pub fn draw(canvas: &HtmlCanvasElement, state: &State) {
    let Some(g) = canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|context| context.dyn_into::<CanvasRenderingContext2d>().ok())
    else {
        return;
    };
    let held = |name: &str| state.buttons.iter().any(|button| button == name);
    let ring = |x: f64, y: f64, radius: f64| {
        g.begin_path();
        // An arc fails only for a negative radius.
        let _ = g.arc(x, y, radius, 0., TAU);
    };
    g.clear_rect(
        0.,
        0.,
        f64::from(canvas.width()),
        f64::from(canvas.height()),
    );
    g.set_line_width(2.);
    for (x, pulled) in [(40., state.triggers[0]), (220., state.triggers[1])] {
        g.set_stroke_style_str(RIM);
        g.stroke_rect(x, 8., 60., 8.);
        g.set_fill_style_str(ON);
        g.fill_rect(x, 8., 60. * pulled, 8.);
    }
    for (x, name, at) in [
        (110., "left-thumb", state.left),
        (210., "right-thumb", state.right),
    ] {
        if held(name) {
            g.set_stroke_style_str(HELD);
            ring(x, 130., 28.);
            g.stroke();
        }
        g.set_stroke_style_str(RIM);
        ring(x, 130., 24.);
        g.stroke();
        g.set_fill_style_str(ON);
        ring(x + at[0] * 20., 130. + at[1] * 20., 7.);
        g.fill();
    }
    for (name, x, y) in BUTTONS {
        ring(x, y, 8.);
        if held(name) {
            g.set_fill_style_str(HELD);
            g.fill();
        } else {
            g.set_stroke_style_str(RIM);
            g.stroke();
        }
    }
}
