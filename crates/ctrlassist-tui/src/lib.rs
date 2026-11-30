//! CtrlAssist's terminal interface. It draws what the SDK client mirrors
//! of the daemon, and every pick is an rpc: it holds nothing of its own.

use std::io;
use std::path::Path;

use anyhow::Result;
use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind};
use futures_util::StreamExt;
use ratatui::widgets::{Block, Paragraph};

/// Runs the interface on the terminal until the person leaves it.
///
/// # Errors
///
/// Fails if the terminal can't be drawn on or read.
pub async fn run(_socket: &Path) -> Result<()> {
    // `init` puts the terminal back as it was on a panic as well.
    let mut terminal = ratatui::try_init()?;
    let outcome = async {
        let mut keys = EventStream::new();
        loop {
            terminal.draw(|frame| {
                frame.render_widget(
                    Paragraph::new("q to leave").block(Block::bordered().title("CtrlAssist")),
                    frame.area(),
                );
            })?;
            match keys.next().await {
                Some(Ok(Event::Key(key)))
                    if key.kind == KeyEventKind::Press && key.code == KeyCode::Char('q') =>
                {
                    return Ok(());
                }
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(error),
                None => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
            }
        }
    }
    .await;
    ratatui::try_restore()?;
    Ok(outcome?)
}
