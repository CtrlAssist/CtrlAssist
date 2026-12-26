//! The interface's own state, moved by keys: which page, where the
//! cursor is, what question is open. Nothing here touches the terminal
//! or the daemon: a key comes in with what the client mirrors, and what
//! to ask of the daemon comes out.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ctrlassist::form::{self, Kind};
use ctrlassist::interface::{self, PadAvailability};
use ctrlassist::{Profile, Setup, binding};

use crate::view::{PadRow, Status, View, pad_label};

/// The two pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Every pad the daemon knows, and the virtual pads.
    Pads,
    /// Every profile, and what each is doing.
    Profiles,
}

/// Which side of a page the keys move in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The list on the left.
    List,
    /// The rows of what the list's cursor is on.
    Detail,
}

/// What to ask of the daemon, or of the loop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Buzz a pad.
    Identify(String),
    /// Stop remembering a pad.
    Forget(String),
    /// Run a profile.
    Start(String),
    /// Stop a setup.
    Stop(String),
    /// Have a node of a setup select a choice.
    Select {
        /// The setup.
        setup: String,
        /// The node.
        node: String,
        /// The choice, by name.
        choice: String,
    },
    /// Ask what taking a setup's changed profile up would cost.
    Cost(String),
    /// Have a setup take its profile up as it is kept now.
    Update(String),
    /// Have the daemon read its files again.
    Reload,
    /// Keep a profile.
    Put {
        /// Its name.
        name: String,
        /// Its text.
        toml: String,
        /// The pad a pick put on one of its parts, to identify once the
        /// profile is kept: one connected, with something to be told
        /// by. A pad that changed places with it is left alone.
        identify: Option<String>,
    },
    /// Stop keeping a profile.
    Delete(String),
    /// Keep a profile under another name, and stop keeping it under
    /// the one it had.
    Rename {
        /// The name it has.
        from: String,
        /// The name it gets.
        to: String,
        /// Its text.
        toml: String,
    },
    /// Leave the interface.
    Quit,
}

/// One row of a profile's detail that Enter acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// Start it, or stop its setup.
    Run,
    /// Take up the profile as it is kept now.
    Update,
    /// A node of its setup that selects, by its place among them.
    Node(usize),
    /// A field of its preset, by key.
    Field(String),
    /// Give it another name.
    Rename,
    /// Keep a copy of it.
    Duplicate,
    /// Stop keeping it.
    Delete,
}

/// One row of a pad's detail that Enter acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadAct {
    /// Buzz it.
    Identify,
    /// Stop remembering it.
    Forget,
}

/// One thing to pick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// What picking it writes or asks for.
    pub value: String,
    /// What a person reads.
    pub label: String,
    /// A few words more, or none.
    pub note: String,
}

/// What a pick is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picking {
    /// A field of a profile's preset.
    Field {
        /// The profile.
        profile: String,
        /// The field's key.
        key: String,
    },
    /// What a node of a setup selects.
    Node {
        /// The setup.
        setup: String,
        /// The node.
        node: String,
    },
}

/// What a typed name is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Naming {
    /// A new profile.
    New,
    /// Another name for the profile that has this one.
    Rename(String),
    /// A copy of the profile that has this name.
    Duplicate(String),
}

/// What is open over the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Modal {
    /// A question; Enter or `y` asks for `request`.
    Confirm {
        /// The question.
        question: String,
        /// What yes asks for.
        request: Request,
    },
    /// A list to pick one of.
    Pick {
        /// What is being picked.
        title: String,
        /// What there is.
        choices: Vec<Choice>,
        /// Where the cursor is.
        cursor: usize,
        /// What the pick is for.
        picking: Picking,
    },
    /// A profile's name being typed.
    Name {
        /// What is asked.
        title: String,
        /// What is typed so far.
        text: String,
        /// What the name is for.
        naming: Naming,
    },
    /// The keys.
    Help,
}

/// A line said to the person: what was done, or why it wasn't.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// The line.
    pub text: String,
    /// Whether it is a refusal.
    pub error: bool,
}

/// The text a new profile is first kept as: the first preset with its
/// pads still to choose, which the daemon keeps as not set up.
const NEW_PROFILE: &str = "mode = \"priority\"\n";

/// The profile the daemon always keeps, which can't be renamed or
/// deleted.
const DEFAULT_PROFILE: &str = "default";

/// The interface's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// The page shown.
    pub page: Page,
    /// Where the keys move.
    pub focus: Focus,
    /// The pad the Pads page's cursor is on, by what it is asked for by.
    pub pad: Option<String>,
    /// The profile the Profiles page's cursor is on, by name.
    pub profile: Option<String>,
    /// The detail's row the cursor is on, by its place.
    pub row: usize,
    /// The row of a profile's detail the cursor is on, by what it is: a
    /// profile's rows come and go as it starts or changes, and the
    /// cursor stays on the row it was put on. Nothing until the cursor
    /// is first moved or used there, when its place stands.
    pub on: Option<Row>,
    /// Whether the profile the cursor is on is one just asked for, a new
    /// name the daemon hasn't published yet.
    pub expecting: bool,
    /// What is open over the page.
    pub modal: Option<Modal>,
    /// What was last said, until the next key.
    pub message: Option<Message>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            page: Page::Profiles,
            focus: Focus::List,
            pad: None,
            profile: None,
            row: 0,
            on: None,
            expecting: false,
            modal: None,
            message: None,
        }
    }
}

/// The rows of a profile's detail, in the order they are shown.
#[must_use]
pub fn profile_rows(view: &View, profile: &Profile) -> Vec<Row> {
    let mut rows = vec![Row::Run];
    if let Some(setup) = view.setup(&profile.name) {
        if setup.stale {
            rows.push(Row::Update);
        }
        rows.extend((0..setup.nodes.len()).map(Row::Node));
    }
    if let Some(values) = view.form_of(profile) {
        let preset = values.get(form::PRESET).cloned().unwrap_or_default();
        rows.extend(
            view.snapshot
                .preset_form
                .fields()
                .iter()
                .filter(|field| field.applies_to(&preset))
                .map(|field| Row::Field(field.key.clone())),
        );
    }
    if profile.name != DEFAULT_PROFILE {
        rows.push(Row::Rename);
    }
    rows.push(Row::Duplicate);
    if profile.name != DEFAULT_PROFILE {
        rows.push(Row::Delete);
    }
    rows
}

/// The rows of a pad's detail.
#[must_use]
pub fn pad_rows(row: &PadRow<'_>) -> Vec<PadAct> {
    match row {
        PadRow::Known(pad) if !pad.connected => vec![PadAct::Identify, PadAct::Forget],
        _ => vec![PadAct::Identify],
    }
}

/// A name as a profile may have it: lowercase letters, digits and
/// hyphens.
fn name_char(typed: char) -> Option<char> {
    let typed = typed.to_ascii_lowercase();
    (typed.is_ascii_lowercase() || typed.is_ascii_digit() || typed == '-').then_some(typed)
}

/// The place after `at` among `len`, or before it, staying within them.
fn moved(at: usize, len: usize, down: bool) -> usize {
    if down {
        (at + 1).min(len.saturating_sub(1))
    } else {
        at.saturating_sub(1)
    }
}

impl App {
    /// Says a line.
    pub fn say(&mut self, text: impl Into<String>) {
        self.message = Some(Message {
            text: text.into(),
            error: false,
        });
    }

    /// Says why something wasn't done.
    pub fn refuse(&mut self, text: impl Into<String>) {
        self.message = Some(Message {
            text: text.into(),
            error: true,
        });
    }

    /// The Pads page's cursor among `rows`: on the pad it was on, or on
    /// the first when that one is gone.
    #[must_use]
    pub fn pad_at(&self, rows: &[PadRow<'_>]) -> usize {
        self.pad
            .as_deref()
            .and_then(|id| rows.iter().position(|row| row.id() == id))
            .unwrap_or(0)
    }

    /// The Profiles page's cursor among `profiles`.
    #[must_use]
    pub fn profile_at(&self, profiles: &[&Profile]) -> usize {
        self.profile
            .as_deref()
            .and_then(|name| profiles.iter().position(|profile| profile.name == name))
            .unwrap_or(0)
    }

    /// Puts each list's cursor on the row it shows, by name, so that it
    /// stays on that row when another sorts above it: at the start, and
    /// when what it was on is gone. A name just asked for is waited for.
    pub fn settle(&mut self, view: &View) {
        if !view.ready() {
            return;
        }
        let profiles = view.listed_profiles();
        let there = |name: &str| profiles.iter().any(|profile| profile.name == name);
        match self.profile.as_deref() {
            Some(name) if there(name) => self.expecting = false,
            Some(_) if self.expecting => {}
            _ => self.profile = profiles.first().map(|profile| profile.name.clone()),
        }
        let pads = view.listed_pads();
        if !self
            .pad
            .as_deref()
            .is_some_and(|id| pads.iter().any(|row| row.id() == id))
        {
            self.pad = pads.first().map(|row| row.id().to_string());
        }
    }

    /// Puts the Profiles page's cursor back on `from`, whose rename to
    /// `to` the daemon refused: the cursor had gone ahead to wait for a
    /// name that isn't coming. One moved elsewhere since is left where
    /// it is.
    pub fn unrenamed(&mut self, from: &str, to: &str) {
        if self.expecting && self.profile.as_deref() == Some(to) {
            self.profile = Some(from.to_string());
            self.expecting = false;
        }
    }

    /// The cursor's place among a profile's `rows`: on the row it was
    /// put on, or where it stood when that row is gone.
    #[must_use]
    pub fn row_at(&self, rows: &[Row]) -> usize {
        self.on
            .as_ref()
            .and_then(|on| rows.iter().position(|row| row == on))
            .unwrap_or_else(|| self.row.min(rows.len().saturating_sub(1)))
    }

    /// Asks whether to take up a setup's changed profile, once the
    /// daemon has said what that costs. Not over something else that is
    /// open by then, nor once the cursor has left that profile: the
    /// answer to a question asked a while ago doesn't take a key meant
    /// for something else.
    pub fn costed(&mut self, view: &View, setup: &str, disruptive: bool) {
        let profiles = view.listed_profiles();
        let on_it = self.page == Page::Profiles
            && profiles
                .get(self.profile_at(&profiles))
                .is_some_and(|profile| profile.name == setup);
        if self.modal.is_some() || !on_it {
            return;
        }
        let question = if disruptive {
            format!(
                "Update {setup}? Its virtual pads are made anew: a game sees its controller disconnect and another connect."
            )
        } else {
            format!("Update {setup}? It is taken up as it runs; a game notices nothing.")
        };
        self.modal = Some(Modal::Confirm {
            question,
            request: Request::Update(setup.to_string()),
        });
    }

    /// Takes a key, with what the client mirrors now, and answers with
    /// what to ask for, if anything.
    pub fn on_key(&mut self, view: &View, key: KeyEvent) -> Option<Request> {
        self.message = None;
        self.settle(view);
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Some(Request::Quit);
        }
        if let Some(modal) = self.modal.take() {
            return self.on_modal_key(view, modal, key.code);
        }
        match key.code {
            KeyCode::Char('q') => return Some(Request::Quit),
            KeyCode::Char('?') => self.modal = Some(Modal::Help),
            // Without the daemon's state there is nothing to move over
            // or ask for.
            _ if !view.ready() => {}
            KeyCode::Char('r') => return Some(Request::Reload),
            KeyCode::Tab | KeyCode::BackTab => {
                self.page = match self.page {
                    Page::Pads => Page::Profiles,
                    Page::Profiles => Page::Pads,
                };
                self.focus = Focus::List;
                self.row = 0;
                self.on = None;
            }
            code => {
                return match self.page {
                    Page::Pads => self.on_pads_key(view, code),
                    Page::Profiles => self.on_profiles_key(view, code),
                };
            }
        }
        None
    }

    /// Moves within a page: answers whether the key was one that moves,
    /// having moved. `rows` is how many rows the detail has.
    fn moves(&mut self, code: KeyCode, rows: usize, list: &mut dyn FnMut(bool)) -> bool {
        match (code, self.focus) {
            (KeyCode::Up | KeyCode::Char('k'), Focus::List) => list(false),
            (KeyCode::Down | KeyCode::Char('j'), Focus::List) => list(true),
            (KeyCode::Up | KeyCode::Char('k'), Focus::Detail) => {
                self.row = moved(self.row, rows, false);
            }
            (KeyCode::Down | KeyCode::Char('j'), Focus::Detail) => {
                self.row = moved(self.row, rows, true);
            }
            (KeyCode::Right | KeyCode::Char('l') | KeyCode::Enter, Focus::List) if rows > 0 => {
                self.focus = Focus::Detail;
                self.row = 0;
            }
            (KeyCode::Left | KeyCode::Char('h') | KeyCode::Esc, Focus::Detail) => {
                self.focus = Focus::List;
                self.row = 0;
            }
            _ => return false,
        }
        true
    }

    fn on_pads_key(&mut self, view: &View, code: KeyCode) -> Option<Request> {
        let rows = view.listed_pads();
        let at = self.pad_at(&rows);
        let acts = rows.get(at).map(pad_rows).unwrap_or_default();
        let mut to = None;
        if self.moves(code, acts.len(), &mut |down| {
            to = Some(moved(at, rows.len(), down));
        }) {
            if let Some(row) = to.and_then(|to| rows.get(to)) {
                self.pad = Some(row.id().to_string());
            }
            return None;
        }
        let row = rows.get(at)?;
        let act = match (code, self.focus) {
            (KeyCode::Enter, Focus::Detail) => *acts.get(self.row)?,
            (KeyCode::Char('i'), _) => PadAct::Identify,
            (KeyCode::Char('f'), _) if acts.contains(&PadAct::Forget) => PadAct::Forget,
            _ => return None,
        };
        match act {
            PadAct::Identify => Some(Request::Identify(row.id().to_string())),
            PadAct::Forget => {
                let name = match row {
                    PadRow::Known(pad) => pad_label(pad),
                    PadRow::Virtual(pad) => pad.id.clone(),
                };
                self.modal = Some(Modal::Confirm {
                    question: format!(
                        "Forget {name}? It is known again the next time it connects."
                    ),
                    request: Request::Forget(row.id().to_string()),
                });
                None
            }
        }
    }

    fn on_profiles_key(&mut self, view: &View, code: KeyCode) -> Option<Request> {
        let profiles = view.listed_profiles();
        let at = self.profile_at(&profiles);
        let rows = profiles
            .get(at)
            .map(|profile| profile_rows(view, profile))
            .unwrap_or_default();
        // The place of the row the cursor is on, among the rows as
        // they are now.
        let row_at = self.row_at(&rows);
        self.row = row_at;
        let mut to = None;
        if self.moves(code, rows.len(), &mut |down| {
            to = Some(moved(at, profiles.len(), down));
        }) {
            if let Some(profile) = to.and_then(|to| profiles.get(to)) {
                self.profile = Some(profile.name.clone());
            }
            self.on = (self.focus == Focus::Detail)
                .then(|| rows.get(self.row).cloned())
                .flatten();
            return None;
        }
        if code == KeyCode::Char('n') {
            self.modal = Some(Modal::Name {
                title: "New profile's name".to_string(),
                text: String::new(),
                naming: Naming::New,
            });
            return None;
        }
        let profile = profiles.get(at)?;
        let row = match (code, self.focus) {
            (KeyCode::Enter, Focus::Detail) => {
                let row = rows.get(row_at)?.clone();
                self.on = Some(row.clone());
                row
            }
            // Start and stop from the list as well, the everyday pick.
            (KeyCode::Char('s'), _) => Row::Run,
            _ => return None,
        };
        self.on_row(view, profile, &row)
    }

    /// Acts on a row of a profile's detail.
    fn on_row(&mut self, view: &View, profile: &Profile, row: &Row) -> Option<Request> {
        let name = &profile.name;
        match row {
            Row::Run => match view.status(profile) {
                status if status.has_setup() => {
                    self.modal = Some(Modal::Confirm {
                        question: format!(
                            "Stop {name}? Its virtual pads go, and its controllers are shown to games again."
                        ),
                        request: Request::Stop(name.clone()),
                    });
                    None
                }
                Status::NotSetUp => {
                    self.refuse(format!(
                        "{name} can't start yet: choose {}",
                        profile.unset.join(" and ")
                    ));
                    None
                }
                Status::Wrong => {
                    let problem = profile
                        .problem
                        .as_ref()
                        .map(ToString::to_string)
                        .unwrap_or_default();
                    self.refuse(format!("{name} can't start: {problem}"));
                    None
                }
                _ => Some(Request::Start(name.clone())),
            },
            Row::Update => Some(Request::Cost(name.clone())),
            Row::Node(at) => {
                let setup = view.setup(name)?;
                let node = setup.nodes.get(*at)?;
                self.modal = Some(Modal::Pick {
                    title: format!("{} has control", node.name),
                    choices: node_choices(view, setup, *at),
                    cursor: node.selected,
                    picking: Picking::Node {
                        setup: name.clone(),
                        node: node.name.clone(),
                    },
                });
                None
            }
            Row::Field(key) => self.on_field(view, profile, key),
            // A setup goes by its profile's name: one whose profile is
            // renamed or deleted would go on running with nothing here
            // to stop it by.
            Row::Rename | Row::Delete if view.status(profile).has_setup() => {
                self.refuse(format!(
                    "{name} is running: stop it before renaming or deleting it"
                ));
                None
            }
            Row::Rename => {
                self.modal = Some(Modal::Name {
                    title: format!("Rename {name} to"),
                    text: name.clone(),
                    naming: Naming::Rename(name.clone()),
                });
                None
            }
            Row::Duplicate => {
                self.modal = Some(Modal::Name {
                    title: format!("Name for a copy of {name}"),
                    text: format!("{name}-copy"),
                    naming: Naming::Duplicate(name.clone()),
                });
                None
            }
            Row::Delete => {
                self.modal = Some(Modal::Confirm {
                    question: format!("Delete the profile {name}?"),
                    request: Request::Delete(name.clone()),
                });
                None
            }
        }
    }

    /// Acts on a field: flips a switch at once, and opens a pick for
    /// anything else.
    fn on_field(&mut self, view: &View, profile: &Profile, key: &str) -> Option<Request> {
        let field = view
            .snapshot
            .preset_form
            .fields()
            .iter()
            .find(|field| field.key == key)?;
        let mut values = view.form_of(profile)?;
        let current = values.get(key).cloned().unwrap_or_default();
        let choices: Vec<Choice> = match &field.kind {
            Kind::Switch => {
                let flipped = if current == "true" { "false" } else { "true" };
                values.insert(key.to_string(), flipped.to_string());
                return Some(Request::Put {
                    name: profile.name.clone(),
                    toml: form::to_toml(view.snapshot.preset_form.fields(), &values),
                    identify: None,
                });
            }
            Kind::Choice { choices } => {
                let preset = values.get(form::PRESET).cloned().unwrap_or_default();
                choices
                    .iter()
                    // A choice of other presets alone isn't this profile's.
                    .filter(|choice| choice.is_offered_in(&preset))
                    .map(|choice| Choice {
                        value: choice.value.clone(),
                        label: choice.label.clone(),
                        note: choice.description.clone(),
                    })
                    .collect()
            }
            Kind::Number { min, max } => (*min..=*max)
                .map(|number| Choice {
                    value: number.to_string(),
                    label: number.to_string(),
                    note: String::new(),
                })
                .collect(),
            Kind::Pad => view
                .listed_pads()
                .into_iter()
                .filter_map(|row| match row {
                    PadRow::Known(pad) => Some(pad),
                    PadRow::Virtual(_) => None,
                })
                .map(|pad| Choice {
                    value: pad.id.clone(),
                    label: pad_label(pad),
                    note: match interface::pad_availability(pad, &profile.name) {
                        PadAvailability::InSetup(setup) => format!("in {setup}"),
                        PadAvailability::Disconnected => "disconnected".to_string(),
                        PadAvailability::Closed => "no access".to_string(),
                        PadAvailability::Free => String::new(),
                    },
                })
                .collect(),
            // A kind a later daemon serves that this version can't show.
            _ => Vec::new(),
        };
        if choices.is_empty() {
            self.refuse(format!("there is nothing to pick for {}", field.label));
            return None;
        }
        let cursor = choices
            .iter()
            .position(|choice| {
                choice.value == current
                    || field.kind == Kind::Pad
                        && view
                            .pad_meant(profile, key)
                            .is_some_and(|pad| pad.id == choice.value)
            })
            .unwrap_or(0);
        self.modal = Some(Modal::Pick {
            title: field.label.clone(),
            choices,
            cursor,
            picking: Picking::Field {
                profile: profile.name.clone(),
                key: key.to_string(),
            },
        });
        None
    }

    fn on_modal_key(&mut self, view: &View, modal: Modal, code: KeyCode) -> Option<Request> {
        match modal {
            Modal::Help => None,
            Modal::Confirm { question, request } => match code {
                KeyCode::Enter | KeyCode::Char('y') => Some(request),
                KeyCode::Esc | KeyCode::Char('n' | 'q') => None,
                _ => {
                    self.modal = Some(Modal::Confirm { question, request });
                    None
                }
            },
            Modal::Pick {
                title,
                choices,
                cursor,
                picking,
            } => {
                let cursor = match code {
                    KeyCode::Esc | KeyCode::Left | KeyCode::Char('h' | 'q') => return None,
                    KeyCode::Enter => {
                        let choice = choices.get(cursor)?;
                        return self.picked(view, &picking, &choice.value);
                    }
                    KeyCode::Up | KeyCode::Char('k') => moved(cursor, choices.len(), false),
                    KeyCode::Down | KeyCode::Char('j') => moved(cursor, choices.len(), true),
                    _ => cursor,
                };
                self.modal = Some(Modal::Pick {
                    title,
                    choices,
                    cursor,
                    picking,
                });
                None
            }
            Modal::Name {
                title,
                mut text,
                naming,
            } => {
                match code {
                    KeyCode::Esc => return None,
                    KeyCode::Enter if !text.is_empty() => return self.named(view, &naming, text),
                    KeyCode::Backspace => {
                        text.pop();
                    }
                    KeyCode::Char(typed) => text.extend(name_char(typed)),
                    _ => {}
                }
                self.modal = Some(Modal::Name {
                    title,
                    text,
                    naming,
                });
                None
            }
        }
    }

    /// What a pick asks for.
    fn picked(&mut self, view: &View, picking: &Picking, value: &str) -> Option<Request> {
        match picking {
            Picking::Node { setup, node } => Some(Request::Select {
                setup: setup.clone(),
                node: node.clone(),
                choice: value.to_string(),
            }),
            Picking::Field { profile, key } => {
                let profile = view.profile(profile)?;
                let mut values = view.form_of(profile)?;
                let fields = view.snapshot.preset_form.fields();
                let (pads, setups) = (&view.snapshot.pads, &view.snapshot.setups);
                // A pad picked for one part moves the parts that had
                // it, as the window's form and the tray's menu do.
                binding::pick(pads, setups, fields, &profile.name, &mut values, key, value);
                let identify =
                    binding::picked_pad(pads, fields, key, value).map(|pad| pad.id.clone());
                Some(Request::Put {
                    name: profile.name.clone(),
                    toml: form::to_toml(fields, &values),
                    identify,
                })
            }
        }
    }

    /// What a typed name asks for.
    fn named(&mut self, view: &View, naming: &Naming, name: String) -> Option<Request> {
        if view.profile(&name).is_some() {
            if *naming != Naming::Rename(name.clone()) {
                self.refuse(format!("there is a profile named {name} already"));
            }
            return None;
        }
        let request = match naming {
            Naming::New => Request::Put {
                name: name.clone(),
                toml: NEW_PROFILE.to_string(),
                identify: None,
            },
            Naming::Duplicate(from) => Request::Put {
                name: name.clone(),
                toml: view.profile(from)?.toml.clone(),
                identify: None,
            },
            Naming::Rename(from) => Request::Rename {
                from: from.clone(),
                to: name.clone(),
                toml: view.profile(from)?.toml.clone(),
            },
        };
        // The cursor goes with the name, to where the profile will be.
        self.profile = Some(name);
        self.expecting = true;
        self.page = Page::Profiles;
        self.focus = Focus::List;
        self.row = 0;
        self.on = None;
        Some(request)
    }
}

/// A node's choices as a pick lists them: each input or output by the
/// name it has in the profile, with the pad behind it where there is one.
#[must_use]
pub fn node_choices(view: &View, setup: &Setup, at: usize) -> Vec<Choice> {
    let Some(node) = setup.nodes.get(at) else {
        return Vec::new();
    };
    node.choices
        .iter()
        .map(|choice| Choice {
            value: choice.clone(),
            label: choice.clone(),
            note: setup
                .sources
                .iter()
                .find(|source| source.name == *choice)
                .and_then(|source| source.pad.as_deref())
                .map(|pad| view.pad_name(pad))
                .unwrap_or_default(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use ctrlassist::Phase;

    use super::*;
    use crate::view::tests::{DUALSENSE, EIGHTBITDO, XBOX, view};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    /// Types `keys`, a character each but for the named ones, and gives
    /// every request they asked for.
    fn typed(app: &mut App, view: &View, keys: &[KeyCode]) -> Vec<Request> {
        keys.iter()
            .filter_map(|code| app.on_key(view, key(*code)))
            .collect()
    }

    fn chars(text: &str) -> Vec<KeyCode> {
        text.chars().map(KeyCode::Char).collect()
    }

    use KeyCode::{Backspace, Down, Enter, Esc, Left, Right, Tab, Up};

    #[test]
    fn it_opens_on_the_profiles_and_tab_goes_to_the_pads_and_back() {
        let view = view(None);
        let mut app = App::default();
        assert_eq!(app.page, Page::Profiles);
        typed(&mut app, &view, &[Tab]);
        assert_eq!(app.page, Page::Pads);
        typed(&mut app, &view, &[Right, Tab]);
        // A page is always entered at its list.
        assert_eq!((app.page, app.focus), (Page::Profiles, Focus::List));
    }

    #[test]
    fn q_and_ctrl_c_leave_and_r_reloads() {
        let view = view(None);
        let mut app = App::default();
        assert_eq!(
            typed(&mut app, &view, &chars("rq")),
            [Request::Reload, Request::Quit]
        );
        let interrupt = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(app.on_key(&view, interrupt), Some(Request::Quit));
    }

    #[test]
    fn the_cursor_stays_on_its_pad_when_the_list_changes_under_it() {
        let mut view = view(None);
        let mut app = App {
            page: Page::Pads,
            ..App::default()
        };
        typed(&mut app, &view, &[Down]);
        assert_eq!(app.pad.as_deref(), Some(XBOX));
        // The pad above it leaves: the cursor is still on the Xbox pad.
        view.snapshot.pads.retain(|pad| pad.id != DUALSENSE);
        assert_eq!(app.pad_at(&view.listed_pads()), 0);
        // And it doesn't run off either end.
        typed(&mut app, &view, &[Up, Up, Down, Down, Down, Down]);
        assert_eq!(app.pad.as_deref(), Some(EIGHTBITDO));
    }

    #[test]
    fn a_pad_is_buzzed_from_its_list_or_its_detail() {
        let view = view(None);
        let mut app = App {
            page: Page::Pads,
            ..App::default()
        };
        assert_eq!(
            typed(&mut app, &view, &chars("i")),
            [Request::Identify(DUALSENSE.to_string())]
        );
        assert_eq!(
            typed(&mut app, &view, &[Down, Right, Enter]),
            [Request::Identify(XBOX.to_string())]
        );
        // A connected pad can't be forgotten.
        assert_eq!(typed(&mut app, &view, &chars("f")), []);
        assert_eq!(app.modal, None);
    }

    #[test]
    fn a_pad_that_is_away_is_forgotten_only_after_a_yes() {
        let view = view(None);
        let mut app = App {
            page: Page::Pads,
            pad: Some(EIGHTBITDO.to_string()),
            ..App::default()
        };
        // No leaves it be.
        assert_eq!(typed(&mut app, &view, &chars("fn")), []);
        assert_eq!(app.modal, None);
        // Yes, from the detail's row.
        assert_eq!(typed(&mut app, &view, &[Right, Down, Enter]), []);
        assert!(matches!(app.modal, Some(Modal::Confirm { .. })));
        assert_eq!(
            typed(&mut app, &view, &[Enter]),
            [Request::Forget(EIGHTBITDO.to_string())]
        );
    }

    #[test]
    fn a_virtual_pad_is_buzzed_by_its_setup_s_name() {
        let view = view(Some(Phase::Running));
        let mut app = App {
            page: Page::Pads,
            pad: Some("virtual:couch/virtual".to_string()),
            ..App::default()
        };
        assert_eq!(
            typed(&mut app, &view, &chars("i")),
            [Request::Identify("virtual:couch/virtual".to_string())]
        );
    }

    #[test]
    fn a_profile_starts_at_once_and_stops_after_a_yes() {
        let stopped = view(None);
        let mut app = App {
            profile: Some("couch".to_string()),
            ..App::default()
        };
        assert_eq!(
            typed(&mut app, &stopped, &chars("s")),
            [Request::Start("couch".to_string())]
        );
        let running = view(Some(Phase::Running));
        assert_eq!(typed(&mut app, &running, &[Right, Enter]), []);
        assert_eq!(
            typed(&mut app, &running, &chars("y")),
            [Request::Stop("couch".to_string())]
        );
        // A failed setup is stopped the same way, which clears it.
        let failed = view(Some(Phase::Failed));
        assert_eq!(
            typed(&mut app, &failed, &[Enter, Enter]),
            [Request::Stop("couch".to_string())]
        );
    }

    #[test]
    fn a_profile_that_cannot_start_says_why_and_asks_for_nothing() {
        let mut view = view(None);
        view.snapshot.profiles[0].unset = vec!["primary".to_string(), "assist".to_string()];
        view.snapshot.profiles[2].problem = Some(ctrlassist::Problem {
            at: "sink.out".to_string(),
            message: "no such input".to_string(),
        });
        let mut app = App {
            profile: Some("default".to_string()),
            ..App::default()
        };
        assert_eq!(typed(&mut app, &view, &chars("s")), []);
        let said = app.message.clone().unwrap();
        assert!(said.error);
        assert_eq!(
            said.text,
            "default can't start yet: choose primary and assist"
        );
        // The next key clears what was said.
        app.profile = Some("graph".to_string());
        assert_eq!(typed(&mut app, &view, &chars("s")), []);
        assert_eq!(
            app.message.unwrap().text,
            "graph can't start: sink.out: no such input"
        );
    }

    #[test]
    fn a_running_toggle_is_handed_over_by_a_pick() {
        let view = view(Some(Phase::Running));
        let mut app = App {
            profile: Some("couch".to_string()),
            ..App::default()
        };
        let couch = view.profile("couch").unwrap();
        assert_eq!(profile_rows(&view, couch)[..2], [Row::Run, Row::Node(0)]);
        typed(&mut app, &view, &[Right, Down, Enter]);
        let Some(Modal::Pick {
            choices, cursor, ..
        }) = &app.modal
        else {
            panic!("no pick opened: {:?}", app.modal);
        };
        // Whoever has it is under the cursor, each with their pad.
        assert_eq!(*cursor, 0);
        let listed: Vec<(&str, &str)> = choices
            .iter()
            .map(|choice| (choice.label.as_str(), choice.note.as_str()))
            .collect();
        assert_eq!(
            listed,
            [
                ("primary", "DualSense Wireless Controller · 4e:14"),
                ("assist", "Xbox Wireless Controller · :3039"),
            ]
        );
        assert_eq!(
            typed(&mut app, &view, &[Down, Enter]),
            [Request::Select {
                setup: "couch".to_string(),
                node: "mux".to_string(),
                choice: "assist".to_string(),
            }]
        );
        assert_eq!(app.modal, None);
    }

    #[test]
    fn a_changed_profile_is_taken_up_after_its_cost_is_said() {
        let mut view = view(Some(Phase::Running));
        view.snapshot.setups[0].stale = true;
        let mut app = App {
            profile: Some("couch".to_string()),
            ..App::default()
        };
        assert_eq!(
            typed(&mut app, &view, &[Right, Down, Enter]),
            [Request::Cost("couch".to_string())]
        );
        // The daemon's answer opens the question, in the words of what
        // it costs.
        app.costed(&view, "couch", true);
        let Some(Modal::Confirm { question, .. }) = &app.modal else {
            panic!("no question opened");
        };
        assert!(question.contains("made anew"), "{question}");
        assert_eq!(typed(&mut app, &view, &[Esc]), []);
        app.costed(&view, "couch", false);
        let Some(Modal::Confirm { question, .. }) = &app.modal else {
            panic!("no question opened");
        };
        assert!(question.contains("notices nothing"), "{question}");
        assert_eq!(
            typed(&mut app, &view, &[Enter]),
            [Request::Update("couch".to_string())]
        );
    }

    /// The row of the field `key` in the detail of `profile`.
    fn row_of(view: &View, profile: &str, key: &str) -> usize {
        profile_rows(view, view.profile(profile).unwrap())
            .iter()
            .position(|row| *row == Row::Field(key.to_string()))
            .unwrap()
    }

    fn at_field(view: &View, profile: &str, key: &str) -> App {
        App {
            profile: Some(profile.to_string()),
            focus: Focus::Detail,
            row: row_of(view, profile, key),
            ..App::default()
        }
    }

    /// A disguise has one pad, so a field between two pads offers it on
    /// and off alone, and its form has no field that is two pads' own.
    #[test]
    fn a_disguise_s_pick_offers_on_and_off() {
        let mut view = view(None);
        view.snapshot.profiles.push(crate::view::tests::profile(
            "solo",
            "mode = \"disguise\"\npad = \"0a:1b:2c:3d:4e:14\"\n",
        ));
        let rows = profile_rows(&view, view.profile("solo").unwrap());
        for key in ["outputs", "assist-gyro", "primary", "assist"] {
            assert!(!rows.contains(&Row::Field(key.to_string())), "{key}");
        }
        for (key, offered) in [
            ("rumble", ["On", "Off"]),
            ("speaker", ["Off", "On"]),
            ("microphone", ["Off", "On"]),
        ] {
            let mut app = at_field(&view, "solo", key);
            typed(&mut app, &view, &[Enter]);
            let Some(Modal::Pick {
                choices, cursor, ..
            }) = &app.modal
            else {
                panic!("no pick opened for {key}");
            };
            let labels: Vec<&str> = choices.iter().map(|choice| choice.label.as_str()).collect();
            assert_eq!(labels, offered, "{key}");
            assert_eq!(*cursor, 0, "{key}");
        }
        let mut app = at_field(&view, "solo", "rumble");
        assert_eq!(
            typed(&mut app, &view, &[Enter, Down, Enter]),
            [Request::Put {
                name: "solo".to_string(),
                toml: "mode = \"disguise\"\npad = \"0a:1b:2c:3d:4e:14\"\nrumble = \"none\"\n"
                    .to_string(),
                identify: None,
            }]
        );

        // A pick opens on what the profile stands at, counted among what
        // is offered: Off is the second of a disguise's two, and the
        // fourth of the field's choices.
        view.snapshot.profiles.push(crate::view::tests::profile(
            "quiet",
            "mode = \"disguise\"\npad = \"0a:1b:2c:3d:4e:14\"\nrumble = \"none\"\n",
        ));
        let mut app = at_field(&view, "quiet", "rumble");
        typed(&mut app, &view, &[Enter]);
        assert!(
            matches!(&app.modal, Some(Modal::Pick { cursor: 1, .. })),
            "{:?}",
            app.modal
        );
    }

    #[test]
    fn a_field_s_pick_is_kept_at_once_as_the_profile_it_makes() {
        let view = view(None);
        let mut app = at_field(&view, "couch", "identity");
        typed(&mut app, &view, &[Enter]);
        let Some(Modal::Pick { title, cursor, .. }) = &app.modal else {
            panic!("no pick opened");
        };
        // The pick opens on what the profile has.
        assert_eq!((title.as_str(), *cursor), ("Identity", 1));
        assert_eq!(
            typed(&mut app, &view, &[Down, Enter]),
            [Request::Put {
                name: "couch".to_string(),
                toml: "mode = \"toggle\"\nprimary = \"0a:1b:2c:3d:4e:14\"\nassist = \"serial:045e:0b12:3039\"\nidentity = \"dualsense\"\n".to_string(),
                identify: None,
            }]
        );
    }

    #[test]
    fn a_switch_flips_with_no_pick() {
        let view = view(None);
        let mut app = at_field(&view, "couch", "managed");
        let asked = typed(&mut app, &view, &[Enter]);
        let [Request::Put { name, toml, .. }] = asked.as_slice() else {
            panic!("{asked:?}");
        };
        assert_eq!(name, "couch");
        assert!(toml.ends_with("managed = true\n"), "{toml}");
        assert_eq!(app.modal, None);
    }

    #[test]
    fn a_pad_picked_for_one_part_that_the_other_has_swaps_the_two() {
        let view = view(None);
        let mut app = at_field(&view, "couch", "primary");
        typed(&mut app, &view, &[Enter]);
        let Some(Modal::Pick {
            choices, cursor, ..
        }) = &app.modal
        else {
            panic!("no pick opened");
        };
        // Every known pad, the one it has under the cursor, one that is
        // away marked so.
        let listed: Vec<(&str, &str)> = choices
            .iter()
            .map(|choice| (choice.value.as_str(), choice.note.as_str()))
            .collect();
        assert_eq!(
            listed,
            [(DUALSENSE, ""), (XBOX, ""), (EIGHTBITDO, "disconnected")]
        );
        assert_eq!(*cursor, 0);
        // The assist's pad picked for the primary: they change places.
        assert_eq!(
            typed(&mut app, &view, &[Down, Enter]),
            [Request::Put {
                name: "couch".to_string(),
                toml: format!(
                    "mode = \"toggle\"\nprimary = \"{XBOX}\"\nassist = \"0a:1b:2c:3d:4e:14\"\nidentity = \"xbox\"\n"
                ),
                identify: Some(XBOX.to_string()),
            }]
        );
    }

    #[test]
    fn a_pad_in_another_setup_is_marked_in_a_pick() {
        let view = view(Some(Phase::Running));
        let mut app = at_field(&view, "default", "mode");
        // `default` has no pads yet: its first pad field.
        app.row = row_of(&view, "default", "primary");
        typed(&mut app, &view, &[Enter]);
        let Some(Modal::Pick { choices, .. }) = &app.modal else {
            panic!("no pick opened");
        };
        assert_eq!(choices[0].note, "in couch");
        assert_eq!(
            typed(&mut app, &view, &[Down, Down, Enter]),
            [Request::Put {
                name: "default".to_string(),
                toml: format!("mode = \"priority\"\nprimary = \"{EIGHTBITDO}\"\n"),
                identify: None,
            }]
        );
    }

    #[test]
    fn a_number_is_picked_from_its_range() {
        let mut view = view(None);
        view.snapshot.profiles[0].toml = "mode = \"unicast\"\n".to_string();
        let mut app = at_field(&view, "default", "outputs");
        assert_eq!(
            typed(&mut app, &view, &[Enter, Down, Enter]),
            [Request::Put {
                name: "default".to_string(),
                toml: "mode = \"unicast\"\noutputs = 3\n".to_string(),
                identify: None,
            }]
        );
    }

    #[test]
    fn the_full_form_has_no_fields_and_the_default_keeps_its_name() {
        let view = view(None);
        assert_eq!(
            profile_rows(&view, view.profile("graph").unwrap()),
            [Row::Run, Row::Rename, Row::Duplicate, Row::Delete]
        );
        let default = profile_rows(&view, view.profile("default").unwrap());
        assert!(!default.contains(&Row::Rename) && !default.contains(&Row::Delete));
        assert!(default.contains(&Row::Duplicate));
    }

    #[test]
    fn a_new_profile_is_named_in_the_letters_a_name_may_have() {
        let view = view(None);
        let mut app = App::default();
        let mut keys = chars("nDen 2!");
        keys.extend([Backspace, Enter]);
        assert_eq!(
            typed(&mut app, &view, &keys),
            [Request::Put {
                name: "den".to_string(),
                toml: "mode = \"priority\"\n".to_string(),
                identify: None,
            }]
        );
        // The cursor is where the profile will be.
        assert_eq!(app.profile.as_deref(), Some("den"));
        // A name that is taken is refused, and nothing typed is nothing asked.
        let mut keys = chars("ncouch");
        keys.push(Enter);
        assert_eq!(typed(&mut app, &view, &keys), []);
        assert!(app.message.clone().unwrap().error);
        assert_eq!(
            typed(&mut app, &view, &[KeyCode::Char('n'), Enter, Esc]),
            []
        );
        assert_eq!(app.modal, None);
    }

    #[test]
    fn a_profile_is_renamed_copied_and_deleted_from_its_last_rows() {
        let view = view(None);
        let rows = profile_rows(&view, view.profile("graph").unwrap());
        let at = |row: Row| rows.iter().position(|found| *found == row).unwrap();
        let on = |row: Row| App {
            profile: Some("graph".to_string()),
            focus: Focus::Detail,
            row: at(row),
            ..App::default()
        };
        let toml = view.profile("graph").unwrap().toml.clone();

        // The name it has is there to edit.
        let mut app = on(Row::Rename);
        let mut keys = vec![Enter, Backspace, Backspace];
        keys.extend(chars("ph-two"));
        keys.push(Enter);
        assert_eq!(
            typed(&mut app, &view, &keys),
            [Request::Rename {
                from: "graph".to_string(),
                to: "graph-two".to_string(),
                toml: toml.clone(),
            }]
        );
        // Its own name back is no rename, and no complaint.
        let mut app = on(Row::Rename);
        assert_eq!(typed(&mut app, &view, &[Enter, Enter]), []);
        assert_eq!(app.message, None);

        let mut app = on(Row::Duplicate);
        assert_eq!(
            typed(&mut app, &view, &[Enter, Enter]),
            [Request::Put {
                name: "graph-copy".to_string(),
                toml,
                identify: None,
            }]
        );

        let mut app = on(Row::Delete);
        assert_eq!(typed(&mut app, &view, &[Enter, Left]), []);
        assert!(app.modal.is_some(), "a key that isn't an answer closed it");
        assert_eq!(
            typed(&mut app, &view, &[Enter]),
            [Request::Delete("graph".to_string())]
        );
    }

    /// The cursor goes ahead to a rename's new name, and back to the old
    /// one if the daemon refuses the rename, unless it was moved since.
    #[test]
    fn a_refused_rename_puts_the_cursor_back_on_the_old_name() {
        let view = view(None);
        let rows = profile_rows(&view, view.profile("graph").unwrap());
        let renaming = || {
            let mut app = App {
                profile: Some("graph".to_string()),
                focus: Focus::Detail,
                row: rows.iter().position(|row| *row == Row::Rename).unwrap(),
                ..App::default()
            };
            let mut keys = vec![Enter];
            keys.extend(chars("-two"));
            keys.push(Enter);
            assert_eq!(typed(&mut app, &view, &keys).len(), 1);
            assert_eq!(app.profile.as_deref(), Some("graph-two"));
            app
        };
        let mut app = renaming();
        app.unrenamed("graph", "graph-two");
        app.settle(&view);
        assert_eq!(
            (app.profile.as_deref(), app.expecting),
            (Some("graph"), false)
        );

        // Moved to another profile before the refusal came, it stays.
        let mut app = renaming();
        typed(&mut app, &view, &[Up]);
        let moved_to = app.profile.clone();
        assert_ne!(moved_to.as_deref(), Some("graph-two"));
        app.unrenamed("graph", "graph-two");
        app.settle(&view);
        assert_eq!(app.profile, moved_to);
    }

    #[test]
    fn a_cost_that_arrives_late_takes_no_key_meant_for_something_else() {
        let mut view = view(Some(Phase::Running));
        view.snapshot.setups[0].stale = true;
        // A name is being typed by the time the answer comes.
        let mut app = App {
            profile: Some("couch".to_string()),
            ..App::default()
        };
        typed(&mut app, &view, &chars("nde"));
        let typing = app.modal.clone();
        app.costed(&view, "couch", true);
        assert_eq!(app.modal, typing);
        // Or the cursor has gone to another profile, or the other page.
        let mut app = App {
            profile: Some("graph".to_string()),
            ..App::default()
        };
        app.costed(&view, "couch", true);
        assert_eq!(app.modal, None);
        let mut app = App {
            profile: Some("couch".to_string()),
            page: Page::Pads,
            ..App::default()
        };
        app.costed(&view, "couch", true);
        assert_eq!(app.modal, None);
    }

    #[test]
    fn the_cursor_stays_on_its_row_when_rows_appear_above_it() {
        let mut view = view(Some(Phase::Running));
        let mut app = App {
            profile: Some("couch".to_string()),
            ..App::default()
        };
        // Down to Identity, and a pick there.
        let identity = row_of(&view, "couch", "identity");
        let mut keys = vec![Right];
        keys.extend(std::iter::repeat_n(Down, identity));
        typed(&mut app, &view, &keys);
        assert_eq!(app.on, Some(Row::Field("identity".to_string())));
        // The pick made the setup stale: Update… is a row above now.
        view.snapshot.setups[0].stale = true;
        assert_eq!(row_of(&view, "couch", "identity"), identity + 1);
        typed(&mut app, &view, &[Enter]);
        let Some(Modal::Pick { title, .. }) = &app.modal else {
            panic!("no pick opened: {:?}", app.modal);
        };
        assert_eq!(title, "Identity");
        typed(&mut app, &view, &[Esc]);
        // The setup stops: the rows above go, and the cursor is still
        // on Identity.
        view.snapshot.setups.clear();
        typed(&mut app, &view, &[Enter]);
        assert!(
            matches!(&app.modal, Some(Modal::Pick { title, .. }) if title == "Identity"),
            "{:?}",
            app.modal
        );
        // A row that is gone leaves the cursor where it stood.
        typed(&mut app, &view, &[Esc]);
        app.on = Some(Row::Update);
        app.row = 0;
        assert_eq!(
            typed(&mut app, &view, &[Enter]),
            [Request::Start("couch".to_string())]
        );
    }

    #[test]
    fn the_list_s_cursor_stays_on_its_profile_when_another_sorts_above_it() {
        // Nothing runs: the default profile is first, and `couch`, after
        // it, is put under the cursor.
        let mut view = view(None);
        let mut app = App::default();
        app.settle(&view);
        assert_eq!(app.profile.as_deref(), Some("default"));
        typed(&mut app, &view, &[Down]);
        assert_eq!(app.profile.as_deref(), Some("couch"));
        // `graph` starts by itself and sorts first.
        let mut started = crate::view::tests::couch(Phase::Running);
        started.name = "graph".to_string();
        view.snapshot.setups.push(started);
        assert_eq!(view.listed_profiles()[0].name, "graph");
        assert_eq!(
            typed(&mut app, &view, &chars("s")),
            [Request::Start("couch".to_string())]
        );
        // The profile under the cursor is deleted elsewhere: the cursor
        // goes to the first, and stays on that one.
        view.snapshot
            .profiles
            .retain(|profile| profile.name != "couch");
        app.settle(&view);
        assert_eq!(app.profile.as_deref(), Some("graph"));
        // A name just asked for is waited for, not given up for the first.
        let mut keys = chars("nden");
        keys.push(Enter);
        typed(&mut app, &view, &keys);
        app.settle(&view);
        assert_eq!(app.profile.as_deref(), Some("den"));
        // The same for the pads.
        assert_eq!(app.pad.as_deref(), Some(DUALSENSE));
    }

    #[test]
    fn a_running_profile_is_not_renamed_or_deleted() {
        let view = view(Some(Phase::Running));
        let rows = profile_rows(&view, view.profile("couch").unwrap());
        for row in [Row::Rename, Row::Delete] {
            let mut app = App {
                profile: Some("couch".to_string()),
                focus: Focus::Detail,
                row: rows.iter().position(|found| *found == row).unwrap(),
                ..App::default()
            };
            assert_eq!(typed(&mut app, &view, &[Enter]), []);
            assert_eq!(app.modal, None);
            assert_eq!(
                app.message.unwrap().text,
                "couch is running: stop it before renaming or deleting it"
            );
        }
    }

    #[test]
    fn a_pad_named_by_its_model_is_found_in_a_pick_and_swapped() {
        let mut view = view(None);
        // The primary is any DualSense, which the one known pad of that
        // model is; the Xbox pad is another model.
        view.snapshot.pads[1].product = 0x0b12;
        view.snapshot.pads[1].vendor = 0x045e;
        view.snapshot.pads[0].product = 0x6003;
        view.snapshot.pads[0].vendor = 0x2dc8;
        view.snapshot.profiles[1].toml =
            format!("mode = \"toggle\"\nprimary = \"model:054c:0ce6\"\nassist = \"{XBOX}\"\n");
        let mut app = at_field(&view, "couch", "primary");
        typed(&mut app, &view, &[Enter]);
        let Some(Modal::Pick { cursor, .. }) = &app.modal else {
            panic!("no pick opened");
        };
        assert_eq!(*cursor, 0, "not on the DualSense");
        // The DualSense picked for the assist: the two change places.
        let mut app = at_field(&view, "couch", "assist");
        assert_eq!(
            typed(&mut app, &view, &[Enter, Up, Enter]),
            [Request::Put {
                name: "couch".to_string(),
                toml: format!(
                    "mode = \"toggle\"\nprimary = \"{XBOX}\"\nassist = \"{DUALSENSE}\"\n"
                ),
                identify: Some(DUALSENSE.to_string()),
            }]
        );
    }

    /// A part named by model whose pad is picked for another part keeps
    /// its model when a start would give it another pad of the model,
    /// as the window's form and the tray's menu have it: the pick is
    /// the one they share.
    #[test]
    fn a_part_named_by_model_keeps_it_when_another_pad_of_the_model_is_free() {
        let mut view = view(None);
        // Two DualSenses and the Xbox pad.
        (view.snapshot.pads[0].vendor, view.snapshot.pads[0].product) = (0x054c, 0x0ce6);
        view.snapshot.pads[0].connected = true;
        view.snapshot.profiles[1].toml =
            format!("mode = \"toggle\"\nprimary = \"model:054c:0ce6\"\nassist = \"{XBOX}\"\n");
        // The pick opens on the pad the primary would take.
        let mut app = at_field(&view, "couch", "primary");
        typed(&mut app, &view, &[Enter]);
        let Some(Modal::Pick {
            cursor, choices, ..
        }) = &app.modal
        else {
            panic!("no pick opened");
        };
        let opened_on = choices[*cursor].value.clone();
        let couch = view.profile("couch").unwrap();
        assert_eq!(view.pad_meant(couch, "primary").unwrap().id, opened_on);
        // That pad picked for the assist: the primary keeps its model,
        // a start giving it the other DualSense.
        let fields = view.snapshot.preset_form.fields();
        let mut app = App::default();
        let picking = Picking::Field {
            profile: "couch".to_string(),
            key: "assist".to_string(),
        };
        let Some(Request::Put { toml, identify, .. }) = app.picked(&view, &picking, &opened_on)
        else {
            panic!("a pick puts the profile");
        };
        let values = form::from_toml(fields, &toml).unwrap();
        assert_eq!(values["primary"], "model:054c:0ce6");
        assert_eq!(values["assist"], opened_on);
        assert_eq!(identify, Some(opened_on));
    }

    #[test]
    fn without_the_daemon_s_state_only_help_and_leaving_do_anything() {
        let gone = View::default();
        let mut app = App::default();
        let before = app.clone();
        let mut keys = chars("rnsif");
        keys.extend([Tab, Down, Right, Enter]);
        assert_eq!(typed(&mut app, &gone, &keys), []);
        assert_eq!(app, before);
        assert_eq!(typed(&mut app, &gone, &chars("??q")), [Request::Quit]);
    }

    #[test]
    fn help_opens_and_any_key_closes_it() {
        let view = view(None);
        let mut app = App::default();
        typed(&mut app, &view, &chars("?"));
        assert_eq!(app.modal, Some(Modal::Help));
        // The key that closes it does nothing else.
        assert_eq!(typed(&mut app, &view, &chars("q")), []);
        assert_eq!(app.modal, None);
    }
}
