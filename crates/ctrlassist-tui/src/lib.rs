//! CtrlAssist's terminal interface. It draws what the SDK client mirrors
//! of the daemon, and every pick is an rpc: it holds nothing of its own.
//!
//! Three parts, as the tray is built: [`view`] is what the client
//! mirrors at one moment; [`app`] is the interface's own state, moved by
//! keys, which answers with what to ask of the daemon; [`draw`] draws the
//! two. The loop here is all that touches the terminal and the daemon.

pub mod app;
pub mod draw;
mod lanes;
pub mod view;

use std::io::IsTerminal;
use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{Event, EventStream, KeyEventKind};
use ctrlassist::form::Field;
use ctrlassist::{DaemonClient, StateWatcher, StateWatcherConfig};
use futures_util::{Stream, StreamExt};
use ratatui::Terminal;
use ratatui::backend::Backend;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc;

use app::{App, Request};
use lanes::Asking;
use view::View;

/// How long Identify buzzes a pad: the command's own default.
const BUZZ: Duration = Duration::from_millis(600);

/// How something asked of the daemon came out.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Answer {
    /// Done, with a line to say of it where the page won't show it.
    Done(Option<String>),
    /// Not done, and why.
    Refused(String),
    /// A rename whose new name is kept and whose old one couldn't be
    /// deleted, and why.
    Both(String),
    /// What taking a setup's changed profile up would cost.
    Cost {
        /// The setup.
        setup: String,
        /// Whether its virtual pads would be made anew.
        disruptive: bool,
    },
}

/// A preset's fields, asked once of each daemon that comes, and beside
/// the loop: a daemon that is slow to answer holds up no key.
#[derive(Debug)]
enum Fields {
    /// Not asked of this daemon yet.
    Unasked,
    /// Asked, and not answered.
    Asking,
    /// The daemon didn't serve them. Not asked again until the daemon
    /// comes anew or a reload is asked for.
    Refused,
    /// What the daemon served.
    Served(Vec<Field>),
}

impl Fields {
    fn served(&self) -> &[Field] {
        match self {
            Self::Served(fields) => fields,
            _ => &[],
        }
    }
}

/// Asks the daemon for what a key asked for.
async fn perform(daemon: DaemonClient, request: Request) -> Answer {
    let refused =
        |what: String, error: &ctrlassist::Error| Answer::Refused(format!("{what}: {error}"));
    match request {
        Request::Identify(pad) => match daemon.identify_pad(&pad, BUZZ).await {
            Ok(()) => Answer::Done(None),
            Err(error) => refused(format!("couldn't buzz {pad}"), &error),
        },
        Request::Forget(pad) => match daemon.forget_pad(&pad).await {
            Ok(()) => Answer::Done(Some(format!("forgot {pad}"))),
            Err(error) => refused(format!("couldn't forget {pad}"), &error),
        },
        Request::Start(name) => match daemon.start_setup(&name).await {
            Ok(()) => Answer::Done(None),
            Err(error) => refused(format!("couldn't start {name}"), &error),
        },
        Request::Stop(name) => match daemon.stop_setup(&name).await {
            Ok(()) => Answer::Done(None),
            Err(error) => refused(format!("couldn't stop {name}"), &error),
        },
        Request::Select {
            setup,
            node,
            choice,
        } => match daemon.select(&setup, &node, Some(&choice)).await {
            Ok(()) => Answer::Done(None),
            Err(error) => refused(format!("couldn't hand {node} to {choice}"), &error),
        },
        Request::Cost(setup) => match daemon.update_setup(&setup, false).await {
            Ok(cost) => Answer::Cost {
                setup,
                disruptive: cost.disruptive,
            },
            Err(error) => refused(format!("couldn't ask what updating {setup} costs"), &error),
        },
        Request::Update(setup) => match daemon.update_setup(&setup, true).await {
            Ok(done) if done.disruptive => {
                Answer::Done(Some(format!("{setup} restarted with its profile")))
            }
            Ok(_) => Answer::Done(Some(format!("{setup} took its profile up as it runs"))),
            Err(error) => refused(format!("couldn't update {setup}"), &error),
        },
        Request::Reload => match daemon.reload().await {
            Ok(read) => Answer::Done(Some(
                if read.changed.is_empty() && read.removed.is_empty() {
                    "read again: nothing had changed".to_string()
                } else {
                    format!(
                        "read again: {} changed, {} gone, {} with something wrong",
                        read.changed.len(),
                        read.removed.len(),
                        read.wrong.len()
                    )
                },
            )),
            Err(error) => refused("couldn't reload".to_string(), &error),
        },
        Request::Put { name, toml } => match daemon.put_profile(&name, &toml).await {
            Ok(()) => Answer::Done(None),
            Err(error) => refused(format!("couldn't keep {name}"), &error),
        },
        Request::Delete(name) => match daemon.delete_profile(&name).await {
            Ok(()) => Answer::Done(Some(format!("deleted {name}"))),
            Err(error) => refused(format!("couldn't delete {name}"), &error),
        },
        Request::Rename { from, to, toml } => {
            if let Err(error) = daemon.put_profile(&to, &toml).await {
                return refused(format!("couldn't keep {to}"), &error);
            }
            match daemon.delete_profile(&from).await {
                Ok(()) => Answer::Done(Some(format!("{from} is now {to}"))),
                Err(error) => Answer::Both(format!(
                    "{to} is kept, but {from} couldn't be deleted: {error}"
                )),
            }
        }
        // The loop leaves before it asks for this.
        Request::Quit => Answer::Done(None),
    }
}

/// Draws what `daemon` mirrors on `terminal` and takes `keys` until the
/// person leaves or the keys end. Each thing asked of the daemon is
/// asked beside the loop, so a slow answer never holds up a key: what
/// is asked of one profile in the order asked, but for a stop, which is
/// asked at once.
///
/// # Errors
///
/// Fails if the terminal can't be drawn on or a key can't be read.
pub async fn follow<B>(
    terminal: &mut Terminal<B>,
    daemon: DaemonClient,
    mut keys: impl Stream<Item = std::io::Result<Event>> + Unpin,
) -> Result<()>
where
    B: Backend,
    B::Error: std::error::Error + Send + Sync + 'static,
{
    // No tick of the watcher's own: nothing here is timed, and what the
    // mirror holds is read again at every event.
    let mut untimed = StateWatcherConfig::default();
    untimed.fallback_poll_interval = Duration::ZERO;
    let mut watcher = StateWatcher::new(&daemon, None, untimed);
    // A preset's fields as they are served, or why they weren't, each
    // with which asking it answers, by its count.
    let (served, mut serves) = mpsc::unbounded_channel::<(u64, Result<Vec<Field>, String>)>();
    let mut asking = Asking::new();
    let mut terminate = signal(SignalKind::terminate())?;
    let mut hangup = signal(SignalKind::hangup())?;
    let mut app = App::default();
    let mut fields = Fields::Unasked;
    // How many times the fields were asked for: an answer to an earlier
    // asking, of a daemon since gone, is not this daemon's.
    let mut asked = 0;
    loop {
        if !daemon.is_available() {
            fields = Fields::Unasked;
        } else if matches!(fields, Fields::Unasked) {
            fields = Fields::Asking;
            asked += 1;
            let (daemon, served) = (daemon.clone(), served.clone());
            tokio::spawn(async move {
                let fields = daemon
                    .preset_form()
                    .await
                    .map_err(|error| error.to_string());
                // The loop having left is no failure.
                let _ = served.send((asked, fields));
            });
        }
        let view = View::of(&daemon, fields.served());
        app.settle(&view);
        terminal.draw(|frame| draw::draw(frame, &view, &app))?;
        tokio::select! {
            key = keys.next() => match key {
                Some(Ok(Event::Key(key))) if key.kind == KeyEventKind::Press => {
                    match app.on_key(&view, key) {
                        Some(Request::Quit) => return Ok(()),
                        Some(request) => {
                            // A reload asks again for fields that were
                            // refused.
                            if request == Request::Reload && matches!(fields, Fields::Refused) {
                                fields = Fields::Unasked;
                            }
                            asking.ask(request, |request| perform(daemon.clone(), request));
                        }
                        None => {}
                    }
                }
                // Anything else, a resize among it, is drawn again for.
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(error.into()),
                None => return Ok(()),
            },
            event = watcher.next() => {
                if event.is_none() {
                    return Ok(());
                }
            }
            Some(answered) = asking.answered(|request| perform(daemon.clone(), request)) => {
                match answered.came {
                    Answer::Done(Some(said)) => app.say(said),
                    // A start that a stop was sent past is refused, as
                    // the stop asked.
                    Answer::Refused(_) if answered.stopped => {}
                    Answer::Refused(why) => {
                        // The cursor went ahead to a new name that isn't
                        // coming.
                        if let Request::Rename { from, to, .. } = &answered.request {
                            app.unrenamed(from, to);
                        }
                        app.refuse(why);
                    }
                    Answer::Both(why) => app.refuse(why),
                    Answer::Cost { setup, disruptive } => app.costed(&view, &setup, disruptive),
                    Answer::Done(None) => {}
                }
            }
            Some(served) = serves.recv() => match served {
                (answers, _) if answers != asked => {}
                (_, Ok(served)) => fields = Fields::Served(served),
                (_, Err(why)) => {
                    fields = Fields::Refused;
                    app.refuse(format!(
                        "the daemon didn't say what a profile's settings are ({why}); r asks again"
                    ));
                }
            },
            _ = terminate.recv() => return Ok(()),
            _ = hangup.recv() => return Ok(()),
        }
    }
}

/// Runs the interface on the terminal until the person leaves it.
///
/// # Errors
///
/// Fails if standard input or output isn't a terminal, if the session
/// to the daemon can't be opened, or if the terminal can't be drawn on
/// or read. The terminal is given back first.
pub async fn run(socket: &Path) -> Result<()> {
    // Said here, where raw mode's own refusal is only an errno.
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        anyhow::bail!(
            "the terminal interface needs a terminal to draw on and read keys from; for a script, see `ctrlassist --help`"
        );
    }
    let daemon = DaemonClient::connect(socket).await?;
    // This puts the terminal back as it was on a panic as well.
    let mut terminal = ratatui::try_init()?;
    let outcome = follow(&mut terminal, daemon, EventStream::new()).await;
    ratatui::try_restore()?;
    outcome
}
