//! Drawing: the page, from what the client mirrors and the interface's
//! own state. Colors are the terminal's own, by name, and nothing is
//! said by color alone.

use ctrlassist::form::{Field, Kind};
use ctrlassist::interface::{Health, Tone, transport_name};
use ctrlassist::{Audio, Pad, Phase, Profile, Setup};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Paragraph, Wrap};

use crate::app::{App, Focus, Modal, PadAct, Page, Row, pad_rows, profile_rows};
use crate::view::{PadRow, Status, View, VirtualPad, hiding_word, pad_label};

/// How wide a detail's labels are.
const LABEL: usize = 12;

fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

/// The color a status is shown in, beside its mark and its word: the
/// tone the window gives the same status.
fn tone(status: Status) -> Style {
    match status.tone() {
        Tone::Success => Style::new().fg(Color::Green),
        Tone::Warn => Style::new().fg(Color::Yellow),
        Tone::Info => Style::new().fg(Color::Blue),
        Tone::Danger => Style::new().fg(Color::Red),
        Tone::Neutral => dim(),
    }
}

/// A detail being put together: headings, plain lines, and the rows the
/// cursor moves over, with which line the cursor's row came to.
struct Detail<'a> {
    lines: Vec<Line<'a>>,
    /// How many rows there are so far.
    rows: usize,
    /// The row the cursor is on, when the keys move in the detail.
    cursor: Option<usize>,
    /// The line the cursor's row is on.
    cursor_line: usize,
}

impl<'a> Detail<'a> {
    /// A detail whose cursor, while the keys move in it, is on `row`.
    fn new(app: &App, row: usize) -> Self {
        Self {
            lines: Vec::new(),
            rows: 0,
            cursor: (app.focus == Focus::Detail).then_some(row),
            cursor_line: 0,
        }
    }

    fn heading(&mut self, text: &'a str) {
        if !self.lines.is_empty() {
            self.lines.push(Line::default());
        }
        self.lines.push(Line::styled(text, dim()));
    }

    fn text(&mut self, line: impl Into<Line<'a>>) {
        self.lines.push(line.into());
    }

    /// A line of a label and what it has, which the cursor passes over.
    fn fact(&mut self, label: &str, value: impl Into<String>) {
        self.lines.push(Line::from(vec![
            Span::styled(format!("  {label:<LABEL$} "), dim()),
            Span::raw(value.into()),
        ]));
    }

    /// A row the cursor moves over and Enter acts on.
    fn row(&mut self, label: &str, value: impl Into<String>) {
        let selected = self.cursor == Some(self.rows);
        let text = format!(
            "{} {label:<LABEL$} {}",
            if selected { "›" } else { " " },
            value.into()
        );
        if selected {
            self.cursor_line = self.lines.len();
            self.lines.push(Line::styled(
                text,
                Style::new().add_modifier(Modifier::REVERSED),
            ));
        } else {
            self.lines.push(Line::raw(text));
        }
        self.rows += 1;
    }

    /// Draws it in `area` under `title`, scrolled so that the cursor's
    /// row shows.
    fn draw(self, frame: &mut Frame, area: Rect, title: Line<'a>, focused: bool) {
        let block = pane(title, focused);
        let height = usize::from(block.inner(area).height);
        let scroll = (self.cursor_line + 1).saturating_sub(height);
        frame.render_widget(
            Paragraph::new(self.lines)
                .block(block)
                .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0)),
            area,
        );
    }
}

/// A pane's frame: the one the keys move in has the brighter border.
fn pane(title: Line<'_>, focused: bool) -> Block<'_> {
    Block::bordered()
        .title(title)
        .border_style(if focused { Style::new() } else { dim() })
}

/// Draws the whole interface.
pub fn draw(frame: &mut Frame, view: &View, app: &App) {
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    draw_header(frame, header, view, app);
    if view.ready() {
        let [list, detail] =
            Layout::horizontal([Constraint::Percentage(38), Constraint::Percentage(62)])
                .areas(body);
        match app.page {
            Page::Pads => draw_pads(frame, list, detail, view, app),
            Page::Profiles => draw_profiles(frame, list, detail, view, app),
        }
    } else {
        draw_absent(frame, body, view);
    }
    draw_footer(frame, footer, app);
    if let Some(modal) = &app.modal {
        draw_modal(frame, body, modal);
    }
}

fn draw_header(frame: &mut Frame, area: Rect, view: &View, app: &App) {
    let tab = |page: Page, name: &'static str| {
        if app.page == page {
            Span::styled(
                format!("[{name}]"),
                bold().add_modifier(Modifier::UNDERLINED),
            )
        } else {
            Span::raw(format!(" {name} "))
        }
    };
    let daemon = match (view.health(), &view.snapshot.daemon) {
        // Not found yet is not away.
        (Health::Looking, _) => Span::raw("daemon ○ looking…"),
        (Health::Offline, _) => {
            Span::styled("daemon ○ not running", Style::new().fg(Color::Yellow))
        }
        // Another patch release than this command: usable, and said.
        (Health::Skew, Some(daemon)) => Span::raw(format!(
            "daemon ● {}, this command {} · {}",
            daemon.version,
            ctrlassist_protocol::VERSION,
            hiding_word(daemon.hiding)
        )),
        (_, Some(daemon)) => Span::raw(format!(
            "daemon ● {} · {}",
            daemon.version,
            hiding_word(daemon.hiding)
        )),
        (_, None) => Span::raw("daemon ● …"),
    };
    let [left, right] = Layout::horizontal([
        Constraint::Min(30),
        Constraint::Length(u16::try_from(daemon.width() + 1).unwrap_or(u16::MAX)),
    ])
    .areas(area);
    frame.render_widget(
        Line::from(vec![
            Span::styled(" CtrlAssist  ", bold()),
            tab(Page::Profiles, "Profiles"),
            Span::raw(" "),
            tab(Page::Pads, "Pads"),
        ]),
        left,
    );
    frame.render_widget(Line::from(daemon), right);
}

/// What is shown in place of the pages while there is nothing to show.
fn draw_absent(frame: &mut Frame, area: Rect, view: &View) {
    let lines = if let Some(theirs) = &view.mismatch {
        vec![
            Line::raw(format!(
                "The daemon is version {theirs}, and this command is {}.",
                ctrlassist_protocol::VERSION
            )),
            Line::raw("Restart the daemon, usually one left running from before an upgrade:"),
            Line::raw("  systemctl --user restart ctrlassist-daemon"),
        ]
    } else if view.alive {
        vec![Line::raw("Reading what the daemon has…")]
    } else if !view.known {
        vec![Line::raw("Looking for the daemon…")]
    } else {
        vec![
            Line::raw("The daemon isn't running. Nothing is lost: this fills in when it starts."),
            Line::raw("  systemctl --user start ctrlassist-daemon"),
        ]
    };
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(Block::bordered()),
        area,
    );
}

fn draw_footer(frame: &mut Frame, area: Rect, app: &App) {
    let line = match &app.message {
        Some(message) if message.error => {
            Line::styled(format!(" ✗ {}", message.text), Style::new().fg(Color::Red))
        }
        Some(message) => Line::raw(format!(" {}", message.text)),
        None => Line::styled(
            match (app.page, app.focus) {
                (Page::Profiles, Focus::List) => {
                    " ↑↓ move  → open  s start/stop  n new  r reload  Tab pads  ? keys  q quit"
                }
                (Page::Pads, Focus::List) => {
                    " ↑↓ move  → open  i identify  f forget  r reload  Tab profiles  ? keys  q quit"
                }
                (_, Focus::Detail) => " ↑↓ move  Enter pick  ← back  ? keys  q quit",
            },
            dim(),
        ),
    };
    frame.render_widget(line, area);
}

/// Draws a list with its cursor, scrolled to keep the cursor in sight.
fn draw_list(
    frame: &mut Frame,
    area: Rect,
    title: &'static str,
    items: Vec<ListItem<'_>>,
    at: usize,
    focused: bool,
) {
    let empty = items.is_empty();
    let list = List::new(items)
        .block(pane(Line::raw(title), focused))
        .highlight_symbol("› ")
        .highlight_style(if focused {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            bold()
        });
    let mut state = ListState::default();
    state.select((!empty).then_some(at));
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_pads(frame: &mut Frame, list: Rect, detail: Rect, view: &View, app: &App) {
    let rows = view.listed_pads();
    let at = app.pad_at(&rows);
    let items = rows
        .iter()
        .map(|row| match row {
            PadRow::Known(pad) => {
                let mark = match (&pad.setup, pad.connected) {
                    (Some(_), _) => Span::styled("▶ ", tone(Status::Running)),
                    (None, true) if pad.closed => Span::styled("● ", dim()),
                    (None, true) => Span::raw("● "),
                    (None, false) => Span::styled("○ ", dim()),
                };
                let name = if pad.connected {
                    Span::raw(pad_label(pad))
                } else {
                    Span::styled(pad_label(pad), dim())
                };
                ListItem::new(Line::from(vec![mark, name]))
            }
            PadRow::Virtual(pad) => ListItem::new(Line::from(vec![
                Span::raw("◆ "),
                Span::raw(format!("{} / {}", pad.setup, pad.sink)),
            ])),
        })
        .collect();
    draw_list(frame, list, "Pads", items, at, app.focus == Focus::List);

    let focused = app.focus == Focus::Detail;
    let Some(row) = rows.get(at) else {
        let mut none = Detail::new(app, app.row);
        none.text("No pad is known yet. Connect a controller.");
        none.draw(frame, detail, Line::default(), focused);
        return;
    };
    let mut shown = Detail::new(app, app.row);
    let title = match row {
        PadRow::Known(pad) => {
            known_pad(&mut shown, view, pad);
            Line::styled(format!(" {} ", pad.name), bold())
        }
        PadRow::Virtual(pad) => {
            virtual_pad(&mut shown, pad);
            Line::styled(format!(" {} / {} ", pad.setup, pad.sink), bold())
        }
    };
    shown.heading("ACTIONS");
    for act in pad_rows(row) {
        match act {
            PadAct::Identify => {
                shown.row("Identify", "buzz, blink and beep it, to tell which it is");
            }
            PadAct::Forget => shown.row("Forget…", "drop it from this list"),
        }
    }
    shown.draw(frame, detail, title, focused);
}

fn known_pad<'a>(shown: &mut Detail<'a>, view: &'a View, pad: &'a Pad) {
    let state = match (&pad.setup, pad.connected) {
        (Some(setup), _) => format!("▶ {setup}"),
        (None, true) if pad.closed => "● Connected, no access".to_string(),
        (None, true) => "● Connected, free".to_string(),
        (None, false) => "○ Disconnected, remembered".to_string(),
    };
    shown.text(Line::raw(format!("  {state}")));
    if pad.setup.is_some() {
        shown.fact(
            "Visibility",
            if pad.hidden {
                "Hidden from games"
            } else {
                "Grabbed, or visible to games"
            },
        );
    }
    shown.heading("INFO");
    shown.fact("Model", format!("{:04x}:{:04x}", pad.vendor, pad.product));
    if !transport_name(pad).is_empty() {
        shown.fact("Connection", transport_name(pad));
    }
    match pad.rumble {
        Some(true) => shown.fact("Rumble", "yes"),
        Some(false) => shown.fact("Rumble", "no"),
        None => {}
    }
    if let Some(battery) = pad.battery {
        shown.fact("Battery", battery.to_string());
    }
    shown.fact("Pad ID", pad.id.clone());
    if !pad.tag().is_empty() {
        shown.fact("Tag", pad.tag().to_string());
    }
    let naming = view.profiles_naming(pad);
    if !naming.is_empty() {
        shown.heading("PROFILES");
        for named in naming {
            let (part, status) = (named.part, named.status);
            shown.fact(
                &named.profile.name,
                format!("{part}  {} {}", status.mark(), status.word()),
            );
        }
    }
}

fn virtual_pad(shown: &mut Detail<'_>, pad: &VirtualPad) {
    shown.text(Line::raw(
        "  ◆ Virtual: games read it in place of the controllers behind it",
    ));
    shown.heading("INFO");
    shown.fact("Profile", pad.setup.clone());
    shown.fact("Identity", pad.identity.clone());
    shown.fact("Node", pad.node.clone());
    // What it says of its battery to games: the lowest behind it.
    if let Some(battery) = pad.battery {
        shown.fact("Battery", battery.to_string());
    }
    shown.fact("Pad ID", pad.id.clone());
}

fn draw_profiles(frame: &mut Frame, list: Rect, detail: Rect, view: &View, app: &App) {
    let profiles = view.listed_profiles();
    let at = app.profile_at(&profiles);
    let items = profiles
        .iter()
        .map(|profile| {
            let status = view.status(profile);
            ListItem::new(Line::from(vec![
                Span::styled(format!("{} ", status.mark()), tone(status)),
                Span::raw(profile.name.as_str()),
            ]))
        })
        .collect();
    draw_list(frame, list, "Profiles", items, at, app.focus == Focus::List);

    let focused = app.focus == Focus::Detail;
    let Some(profile) = profiles.get(at) else {
        let mut none = Detail::new(app, app.row);
        none.text("No profile yet. Press n to make one.");
        none.draw(frame, detail, Line::default(), focused);
        return;
    };
    let status = view.status(profile);
    let title = Line::from(vec![
        Span::styled(format!(" {} ", profile.name), bold()),
        Span::styled(
            format!("{} {} ", status.mark(), status.word()),
            tone(status),
        ),
    ]);
    let mut shown = Detail::new(app, app.row_at(&profile_rows(view, profile)));
    profile_detail(&mut shown, view, profile);
    shown.draw(frame, detail, title, focused);
}

/// A profile's detail: its rows, in the order [`profile_rows`] has
/// them, under their headings, with what else there is to read between.
fn profile_detail<'a>(shown: &mut Detail<'a>, view: &'a View, profile: &'a Profile) {
    let status = view.status(profile);
    let setup = view.setup(&profile.name);
    let values = view.form_of(profile);
    let mut rows = profile_rows(view, profile).into_iter().peekable();

    shown.heading("STATUS");
    if let Some(problem) = &profile.problem {
        shown.text(Line::styled(
            format!("  ! {problem}"),
            Style::new().fg(Color::Red),
        ));
    }
    if let Some(reason) = setup.and_then(|setup| setup.reason.as_deref()) {
        shown.text(Line::raw(format!("  {reason}")));
    }
    if let Some(setup) = setup {
        for line in amiss_lines(view, setup) {
            shown.text(Line::raw(format!("  {line}")));
        }
    }
    while let Some(row) = rows.next_if(|row| matches!(row, Row::Run | Row::Update)) {
        match row {
            Row::Run if status.has_setup() => shown.row(
                "Stop…",
                match status {
                    Status::Held => "it waits for a controller that left",
                    Status::Failed => "it failed; stopping clears it",
                    Status::Starting => "it is starting",
                    _ => "games see its virtual controller",
                },
            ),
            Row::Run => shown.row(
                "Start",
                match status {
                    Status::NotSetUp => "its controllers are still to choose",
                    Status::Wrong => "it can't run as it is written",
                    Status::Waiting => {
                        "a controller it names is away, or in a profile that is running"
                    }
                    _ => "games see only the controllers themselves",
                },
            ),
            _ => shown.row("Update…", "the profile has changed since this started"),
        }
    }

    if let Some(setup) = setup {
        if !setup.nodes.is_empty() {
            shown.heading("HAS CONTROL");
        }
        while let Some(Row::Node(at)) = rows.next_if(|row| matches!(row, Row::Node(_))) {
            let Some(node) = setup.nodes.get(at) else {
                continue;
            };
            let has = node
                .choices
                .get(node.selected)
                .map(String::as_str)
                .unwrap_or_default();
            let pad = setup
                .sources
                .iter()
                .find(|source| source.name == has)
                .and_then(|source| source.pad.as_deref())
                .map(|pad| format!("  {}", view.pad_name(pad)))
                .unwrap_or_default();
            shown.row(&node.name, format!("{has}{pad}"));
        }
        shown.heading("RUNNING WITH");
        for source in &setup.sources {
            let pad = source
                .pad
                .as_deref()
                .map_or_else(|| "—".to_string(), |pad| view.pad_name(pad));
            let away = if source.present || setup.phase != Phase::Held {
                ""
            } else {
                "  ⏸ away"
            };
            shown.fact(&source.name, format!("{pad}{away}"));
        }
        for sink in &setup.sinks {
            shown.fact(
                &sink.name,
                format!(
                    "◆ {} {}",
                    sink.identity,
                    sink.node.as_deref().unwrap_or_default()
                ),
            );
        }
    }

    if let Some(values) = &values {
        shown.heading("SETTINGS");
        while let Some(Row::Field(key)) = rows.next_if(|row| matches!(row, Row::Field(_))) {
            let Some(field) = view
                .snapshot
                .preset_form
                .fields()
                .iter()
                .find(|field| field.key == key)
            else {
                continue;
            };
            let value = values.get(&key).map(String::as_str).unwrap_or_default();
            shown.row(&field.label, field_value(view, field, value));
        }
    } else {
        shown.heading("FILE");
        if view.snapshot.preset_form.fields().is_empty() {
            shown.text(Line::styled("  (waiting for the daemon's fields)", dim()));
        }
        for line in profile.toml.lines() {
            shown.text(Line::raw(format!("  {line}")));
        }
    }

    shown.heading("PROFILE");
    let held_by_setup = if status.has_setup() {
        "stop it first"
    } else {
        ""
    };
    for row in rows {
        match row {
            Row::Rename => shown.row("Rename…", held_by_setup),
            Row::Duplicate => shown.row("Duplicate…", ""),
            Row::Delete => shown.row("Delete…", held_by_setup),
            _ => {}
        }
    }
}

/// What is amiss with a setup, if anything: pads a game may see twice,
/// and what keeps its audio from being heard, which is that there is
/// none, or which of its pads have no sound card.
fn amiss_lines(view: &View, setup: &Setup) -> Vec<String> {
    let mut lines: Vec<String> = setup
        .sources_seen_twice(&view.snapshot.pads)
        .map(|source| {
            format!(
                "{} isn't hidden: some games see it twice and stutter",
                source.name
            )
        })
        .collect();
    if let Some(Audio::Off { reason }) = view.snapshot.daemon.as_ref().map(|daemon| &daemon.audio)
        && setup.has_audio()
    {
        lines.push(format!("no audio: {reason}"));
    }
    let silent = setup.sources.iter().filter(|source| source.no_card);
    lines.extend(silent.map(|source| format!("{} has no sound card", source.name)));
    lines
}

/// What a field has, as a person reads it.
fn field_value(view: &View, field: &Field, value: &str) -> String {
    match &field.kind {
        Kind::Choice { choices } => choices
            .iter()
            .find(|choice| choice.value == value)
            .map_or_else(|| value.to_string(), |choice| choice.label.clone()),
        Kind::Pad if value.is_empty() => "— choose —".to_string(),
        Kind::Pad => view.pad_name(value),
        Kind::Switch => if value == "true" { "on" } else { "off" }.to_string(),
        _ => value.to_string(),
    }
}

/// An area of at most `width` by `height` in the middle of `area`.
fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn draw_modal(frame: &mut Frame, area: Rect, modal: &Modal) {
    let width = area.width.saturating_sub(8).min(72);
    match modal {
        Modal::Confirm { question, .. } => {
            let inner = usize::from(width.saturating_sub(4)).max(1);
            let lines = u16::try_from(question.chars().count().div_ceil(inner)).unwrap_or(1);
            let at = centered(area, width, lines + 4);
            frame.render_widget(Clear, at);
            frame.render_widget(
                Paragraph::new(vec![
                    Line::raw(question.as_str()),
                    Line::default(),
                    Line::styled("Enter yes   Esc no", dim()),
                ])
                .wrap(Wrap { trim: true })
                .block(Block::bordered().title(" Sure? ")),
                at,
            );
        }
        Modal::Pick {
            title,
            choices,
            cursor,
            ..
        } => {
            let height = u16::try_from(choices.len() + 2).unwrap_or(u16::MAX);
            let at = centered(area, width, height);
            frame.render_widget(Clear, at);
            let items: Vec<ListItem<'_>> = choices
                .iter()
                .map(|choice| {
                    let mut spans = vec![Span::raw(choice.label.as_str())];
                    if !choice.note.is_empty() {
                        spans.push(Span::styled(format!("  {}", choice.note), dim()));
                    }
                    ListItem::new(Line::from(spans))
                })
                .collect();
            let list = List::new(items)
                .block(Block::bordered().title(format!(" {title} ")))
                .highlight_symbol("› ")
                .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
            let mut state = ListState::default();
            state.select(Some(*cursor));
            frame.render_stateful_widget(list, at, &mut state);
        }
        Modal::Name { title, text, .. } => {
            let at = centered(area, width, 5);
            frame.render_widget(Clear, at);
            frame.render_widget(
                Paragraph::new(vec![
                    Line::raw(format!("{text}▏")),
                    Line::default(),
                    Line::styled(
                        "lowercase letters, digits and hyphens   Enter keep   Esc cancel",
                        dim(),
                    ),
                ])
                .block(Block::bordered().title(format!(" {title} "))),
                at,
            );
        }
        Modal::Help => {
            let keys = [
                ("↑ ↓  or  k j", "move"),
                (
                    "→ Enter  or  l",
                    "open what is under the cursor, or pick its row",
                ),
                ("← Esc  or  h", "back"),
                ("Tab", "the other page"),
                ("s", "start or stop the profile"),
                ("n", "a new profile"),
                ("i", "identify the pad: buzz, blink and beep it"),
                ("f", "forget a pad that is away"),
                ("r", "have the daemon read its files again"),
                ("q  or  Ctrl-C", "leave; nothing that runs is changed"),
            ];
            let at = centered(
                area,
                width,
                u16::try_from(keys.len() + 2).unwrap_or(u16::MAX),
            );
            frame.render_widget(Clear, at);
            let lines: Vec<Line<'_>> = keys
                .iter()
                .map(|(key, what)| {
                    Line::from(vec![
                        Span::styled(format!(" {key:<16}"), bold()),
                        Span::raw(*what),
                    ])
                })
                .collect();
            frame.render_widget(
                Paragraph::new(lines).block(Block::bordered().title(" Keys ")),
                at,
            );
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use ctrlassist::Phase;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::app::{Choice, Naming, Picking, Request};
    use crate::view::tests::{EIGHTBITDO, view};

    /// The screen as text, one string a line, with trailing blanks cut.
    pub(crate) fn screen(view: &View, app: &App, width: u16, height: u16) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, view, app)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    /// Whether some line of the screen has `text`.
    fn shows(screen: &[String], text: &str) -> bool {
        screen.iter().any(|line| line.contains(text))
    }

    #[track_caller]
    fn assert_shows(screen: &[String], text: &str) {
        assert!(
            shows(screen, text),
            "no {text:?} in:\n{}",
            screen.join("\n")
        );
    }

    /// A daemon on another patch release is talked to, and the header
    /// says both versions.
    #[test]
    fn a_daemon_a_patch_release_apart_is_said_in_the_header() {
        let mut view = view(Some(Phase::Running));
        let ours = ctrlassist_protocol::VERSION;
        let line = ours
            .rsplit_once('.')
            .expect("a version has three numbers")
            .0;
        let theirs = format!("{line}.99");
        view.snapshot
            .daemon
            .as_mut()
            .expect("the fixture's daemon")
            .version
            .clone_from(&theirs);
        let screen = screen(&view, &App::default(), 104, 30);
        assert!(
            screen[0].ends_with(&format!(
                "daemon ● {theirs}, this command {ours} · hiding service"
            )),
            "{}",
            screen[0]
        );
        // And the pages are there all the same.
        assert_shows(&screen, "│› ▶ couch");
    }

    #[test]
    fn the_profiles_page_lists_each_profile_with_its_mark_and_shows_one() {
        let view = view(Some(Phase::Running));
        let screen = screen(&view, &App::default(), 104, 30);
        assert!(
            screen[0].starts_with(" CtrlAssist  [Profiles]  Pads"),
            "{}",
            screen[0]
        );
        assert!(
            screen[0].ends_with(&format!(
                "daemon ● {} · hiding service",
                ctrlassist_protocol::VERSION
            )),
            "{}",
            screen[0]
        );
        // The running one first, and under the cursor.
        assert_shows(&screen, "│› ▶ couch");
        assert_shows(&screen, "│  ○ default");
        assert_shows(&screen, "│    graph");
        assert_shows(&screen, " couch ▶ Running ");
        assert_shows(&screen, "Stop…        games see its virtual controller");
        assert_shows(&screen, "HAS CONTROL");
        assert_shows(
            &screen,
            "mux          primary  DualSense Wireless Controller · 4e:14",
        );
        assert_shows(
            &screen,
            "primary      DualSense Wireless Controller · 4e:14",
        );
        assert_shows(&screen, "virtual      ◆ xbox /dev/input/event27");
        assert_shows(&screen, "Mode         Toggle");
        assert_shows(
            &screen,
            "Primary      DualSense Wireless Controller · 4e:14",
        );
        assert_shows(&screen, "Identity     Xbox");
        assert_shows(&screen, "Managed      off");
        assert_shows(&screen, "Rename…      stop it first");
        assert_shows(&screen, "Delete…      stop it first");
        assert_eq!(
            screen[29],
            " ↑↓ move  → open  s start/stop  n new  r reload  Tab pads  ? keys  q quit"
        );
    }

    #[test]
    fn a_held_setup_says_which_pad_is_away_and_a_failed_one_why() {
        let mut held = view(Some(Phase::Held));
        let app = App::default();
        let screen_held = screen(&held, &app, 100, 30);
        assert_shows(&screen_held, "│› ⏸ couch");
        assert_shows(&screen_held, "it waits for a controller that left");
        assert_shows(
            &screen_held,
            "DualSense Wireless Controller · 4e:14  ⏸ away",
        );
        held.snapshot.setups[0].phase = Phase::Failed;
        held.snapshot.setups[0].reason = Some("the virtual pad couldn't be made".to_string());
        let screen_failed = screen(&held, &app, 100, 30);
        assert_shows(&screen_failed, "│› ■ couch");
        assert_shows(&screen_failed, "the virtual pad couldn't be made");
        assert_shows(&screen_failed, "it failed; stopping clears it");
    }

    #[test]
    fn a_setup_s_audio_says_what_keeps_it_from_being_heard() {
        let mut view = view(Some(Phase::Running));
        let app = App::default();
        let said = |view: &View| screen(view, &app, 100, 30);
        assert_shows(&said(&view), "Speaker      Off");
        assert!(!shows(&said(&view), "audio"));
        view.snapshot.setups[0].sinks[0].speakers = vec!["primary".to_string()];
        view.snapshot.daemon.as_mut().unwrap().audio = Audio::Off {
            reason: "PipeWire went away".to_string(),
        };
        assert_shows(&said(&view), "no audio: PipeWire went away");
        view.snapshot.daemon.as_mut().unwrap().audio = Audio::On;
        view.snapshot.setups[0].sources[0].no_card = true;
        assert!(!shows(&said(&view), "twice"));
        view.snapshot.setups[0].sinks[0].identity = "dualsense".to_string();
        for pad in &mut view.snapshot.pads {
            (pad.vendor, pad.hidden) = (0x054c, false);
        }
        assert_shows(&said(&view), "isn't hidden: some games see it twice");
        let source = view.snapshot.setups[0].sources[0].name.clone();
        assert_shows(&said(&view), &format!("{source} has no sound card"));
    }

    #[test]
    fn the_cursor_s_row_is_marked_and_a_long_detail_scrolls_to_it() {
        let view = view(Some(Phase::Running));
        let rows = profile_rows(&view, view.profile("couch").unwrap());
        let mut app = App {
            focus: Focus::Detail,
            row: 0,
            ..App::default()
        };
        assert_shows(&screen(&view, &app, 100, 30), "│› Stop…");
        // On a short terminal the last row is still in sight.
        app.row = rows.len() - 1;
        let short = screen(&view, &app, 100, 12);
        assert_shows(&short, "│› Delete…");
        assert!(!shows(&short, "Stop…"), "{}", short.join("\n"));
        assert_eq!(short[11], " ↑↓ move  Enter pick  ← back  ? keys  q quit");
    }

    #[test]
    fn a_profile_in_the_full_form_shows_its_text_and_a_wrong_one_why() {
        let mut view = view(None);
        view.snapshot.profiles[2].problem = Some(ctrlassist::Problem {
            at: "sink.out".to_string(),
            message: "no such input".to_string(),
        });
        let app = App {
            profile: Some("graph".to_string()),
            ..App::default()
        };
        let screen = screen(&view, &app, 100, 30);
        assert_shows(&screen, "│› ! graph");
        assert_shows(&screen, " graph ! Wrong ");
        assert_shows(&screen, "! sink.out: no such input");
        assert_shows(&screen, "FILE");
        assert_shows(&screen, "[source.one]");
        assert!(!shows(&screen, "SETTINGS"));
    }

    #[test]
    fn the_pads_page_lists_pads_by_how_they_are_and_shows_one() {
        let view = view(Some(Phase::Running));
        let mut app = App {
            page: Page::Pads,
            ..App::default()
        };
        let first = screen(&view, &app, 114, 30);
        assert_shows(&first, "[Pads]");
        assert_shows(&first, "│› ▶ DualSense Wireless Controller · 4e:14");
        assert_shows(&first, "│  ▶ Xbox Wireless Controller · :3039");
        assert_shows(&first, "│  ○ 8BitDo Pro 2 · 02:03");
        assert_shows(&first, "│  ◆ couch / virtual");
        assert_shows(&first, "▶ couch");
        assert_shows(&first, "Visibility   Hidden from games");
        assert_shows(&first, "Model        054c:0ce6");
        assert_shows(&first, "Connection   USB");
        assert_shows(&first, "Pad ID       address:0a:1b:2c:3d:4e:14");
        assert_shows(&first, "couch        primary  ▶ Running");
        assert_shows(
            &first,
            "Identify     buzz, blink and beep it, to tell which it is",
        );
        assert!(!shows(&first, "Forget…"));

        app.pad = Some(EIGHTBITDO.to_string());
        let away = screen(&view, &app, 100, 30);
        assert_shows(&away, "○ Disconnected, remembered");
        assert_shows(&away, "Forget…      drop it from this list");

        // Connected again, and another user's to open.
        let mut theirs = view.clone();
        for pad in &mut theirs.snapshot.pads {
            if pad.id == EIGHTBITDO {
                (pad.connected, pad.closed) = (true, true);
            }
        }
        let closed = screen(&theirs, &app, 100, 30);
        assert_shows(&closed, "● Connected, no access");

        app.pad = Some("virtual:couch/virtual".to_string());
        let made = screen(&view, &app, 100, 30);
        assert_shows(&made, "◆ Virtual");
        assert_shows(&made, "Node         /dev/input/event27");
        // Neither says anything of a battery it hasn't.
        assert!(!shows(&first, "Battery") && !shows(&made, "Battery"));

        // A pad's battery, and the one its virtual pad says to games.
        let mut charged = view;
        let low = ctrlassist::Battery {
            percent: 25,
            state: ctrlassist::BatteryState::Charging,
        };
        for pad in &mut charged.snapshot.pads {
            if pad.id.ends_with("4e:14") {
                pad.battery = Some(low);
            }
        }
        charged.snapshot.setups[0].sinks[0].battery = Some(low);
        let said = screen(&charged, &app, 100, 30);
        assert_shows(&said, "Battery      25%, charging");
        app.pad = None;
        let own = screen(&charged, &app, 110, 30);
        assert_shows(&own, "Battery      25%, charging");
    }

    #[test]
    fn without_the_daemon_it_says_so_and_how_to_start_it() {
        let app = App::default();
        // Not found yet: looked for, and not said to be away.
        let unknown = screen(&View::default(), &app, 100, 12);
        assert_shows(&unknown, "daemon ○ looking…");
        assert_shows(&unknown, "Looking for the daemon…");
        assert!(!shows(&unknown, "not running"));
        assert!(!shows(&unknown, "systemctl"));
        let gone = View {
            known: true,
            ..View::default()
        };
        let screen_gone = screen(&gone, &app, 100, 12);
        assert_shows(&screen_gone, "daemon ○ not running");
        assert_shows(&screen_gone, "systemctl --user start ctrlassist-daemon");
        let mut other = view(None);
        other.mismatch = Some("0.4.0".to_string());
        let screen_other = screen(&other, &app, 100, 12);
        assert_shows(&screen_other, "The daemon is version 0.4.0");
        let arriving = View {
            known: true,
            alive: true,
            ..View::default()
        };
        assert_shows(
            &screen(&arriving, &app, 100, 12),
            "Reading what the daemon has…",
        );
    }

    #[test]
    fn what_is_open_is_drawn_over_the_page() {
        let view = view(None);
        let mut app = App {
            modal: Some(Modal::Confirm {
                question: "Delete the profile graph?".to_string(),
                request: Request::Delete("graph".to_string()),
            }),
            ..App::default()
        };
        let asked = screen(&view, &app, 100, 30);
        assert_shows(&asked, " Sure? ");
        assert_shows(&asked, "Delete the profile graph?");
        assert_shows(&asked, "Enter yes   Esc no");

        app.modal = Some(Modal::Pick {
            title: "Identity".to_string(),
            choices: vec![
                Choice {
                    value: "generic".to_string(),
                    label: "Generic".to_string(),
                    note: "A plain gamepad".to_string(),
                },
                Choice {
                    value: "xbox".to_string(),
                    label: "Xbox".to_string(),
                    note: String::new(),
                },
            ],
            cursor: 1,
            picking: Picking::Field {
                profile: "couch".to_string(),
                key: "identity".to_string(),
            },
        });
        let picking = screen(&view, &app, 100, 30);
        assert_shows(&picking, " Identity ");
        assert_shows(&picking, "│  Generic  A plain gamepad");
        assert_shows(&picking, "│› Xbox");

        app.modal = Some(Modal::Name {
            title: "New profile's name".to_string(),
            text: "den".to_string(),
            naming: Naming::New,
        });
        let naming = screen(&view, &app, 100, 30);
        assert_shows(&naming, " New profile's name ");
        assert_shows(&naming, "│den▏");

        app.modal = Some(Modal::Help);
        assert_shows(&screen(&view, &app, 100, 30), "start or stop the profile");
    }

    #[test]
    fn what_was_said_takes_the_footer_until_the_next_key() {
        let view = view(None);
        let mut app = App::default();
        app.refuse("couch is already running");
        assert_eq!(
            screen(&view, &app, 100, 30)[29],
            " ✗ couch is already running"
        );
        app.say("3 profiles read again");
        assert_eq!(screen(&view, &app, 100, 30)[29], " 3 profiles read again");
    }

    #[test]
    fn it_draws_on_a_terminal_too_small_to_show_much() {
        let view = view(Some(Phase::Running));
        let app = App {
            modal: Some(Modal::Help),
            ..App::default()
        };
        for (width, height) in [(1, 1), (10, 3), (20, 5), (40, 8)] {
            screen(&view, &app, width, height);
        }
    }
}
