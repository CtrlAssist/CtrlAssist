//! What is said of a request once the daemon has answered: one sentence
//! for each thing that can come of each kind of request, the daemon's
//! own reason beside it. An interface shows the two its own way: on a
//! banner, on a status line, in a notification.

use super::i18n::gettext;
use super::requests::{Outcome, Request};
use crate::ReloadReport;

/// How what is said of a request bears on the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    /// It was done, and something of it is worth saying.
    Done,
    /// Part of it was done, and what was kept stands.
    Partial,
    /// It wasn't done.
    Refused,
}

/// What is said of a request once the daemon has answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// How it bears on the person.
    pub kind: NoticeKind,
    /// The sentence.
    pub title: String,
    /// The daemon's own reason, in English, where it gave one.
    pub reason: Option<String>,
}

impl Notice {
    /// The two in one line, the reason after the sentence, for an
    /// interface with a line to say it on.
    #[must_use]
    pub fn line(&self) -> String {
        match &self.reason {
            // Translators: a sentence, then the daemon's own reason for it
            Some(reason) => gettext("{0}: {1}")
                .replace("{0}", &self.title)
                .replace("{1}", reason),
            None => self.title.clone(),
        }
    }
}

impl Request {
    /// What is said when the daemon refuses it.
    #[must_use]
    pub fn refusal(&self) -> String {
        match self {
            Self::Put { name, .. } => {
                gettext("The change to '{0}' couldn't be kept").replace("{0}", name)
            }
            Self::Start(_) => gettext("The profile couldn't be started"),
            Self::Stop(_) => gettext("The setup couldn't be stopped"),
            Self::Update(_) => gettext("The setup couldn't be updated"),
            Self::Cost(_) => gettext("What an update would cost couldn't be asked"),
            Self::Select { .. } => gettext("Control couldn't be handed over"),
            Self::Copy { .. } => gettext("The profile couldn't be duplicated"),
            Self::Rename { .. } => gettext("The profile couldn't be renamed"),
            Self::Delete(name) => gettext("'{0}' couldn't be deleted").replace("{0}", name),
            Self::Identify(_) => gettext("The pad couldn't be identified"),
            Self::Forget(_) => gettext("The pad couldn't be forgotten"),
            Self::Reload => gettext("The daemon couldn't reload"),
        }
    }
}

/// What a reload found, in a line.
#[must_use]
pub fn reload_line(reloaded: &ReloadReport) -> String {
    let read = reloaded.changed.len();
    let gone = reloaded.removed.len();
    if read == 0 && gone == 0 {
        return gettext("Nothing changed on disk");
    }
    let mut parts = Vec::new();
    if read > 0 {
        parts.push(gettext("{0} read again").replace("{0}", &read.to_string()));
    }
    if gone > 0 {
        parts.push(gettext("{0} gone").replace("{0}", &gone.to_string()));
    }
    if !reloaded.updating.is_empty() {
        parts.push(
            gettext("{0} running updated").replace("{0}", &reloaded.updating.len().to_string()),
        );
    }
    gettext("Profiles: {0}").replace("{0}", &parts.join(", "))
}

/// What is said of `request` now that `outcome` came of it, or nothing
/// where what it did shows for itself, as a profile started does.
#[must_use]
pub fn notice(request: &Request, outcome: &Outcome) -> Option<Notice> {
    let said = |kind, title: String, reason: Option<String>| {
        Some(Notice {
            kind,
            title,
            reason,
        })
    };
    match (request, outcome) {
        (_, Outcome::Refused(error)) => said(
            NoticeKind::Refused,
            request.refusal(),
            Some(error.to_string()),
        ),
        (Request::Put { name, .. }, Outcome::Untaken(error)) => said(
            NoticeKind::Partial,
            gettext("The change to '{0}' was kept, but the running profile couldn't take it up")
                .replace("{0}", name),
            Some(error.to_string()),
        ),
        (Request::Rename { from, to, .. }, Outcome::HalfRenamed(error)) => said(
            NoticeKind::Partial,
            gettext("'{0}' is kept, but '{1}' couldn't be deleted")
                .replace("{0}", to)
                .replace("{1}", from),
            Some(error.to_string()),
        ),
        (Request::Put { name, .. }, Outcome::Restarted { .. }) => said(
            NoticeKind::Done,
            gettext("'{0}' restarted to take the change").replace("{0}", name),
            None,
        ),
        (Request::Update(name), Outcome::Updated { disruptive: true }) => said(
            NoticeKind::Done,
            gettext("'{0}' restarted with its profile").replace("{0}", name),
            None,
        ),
        (Request::Update(name), Outcome::Updated { disruptive: false }) => said(
            NoticeKind::Done,
            gettext("'{0}' took its profile up as it runs").replace("{0}", name),
            None,
        ),
        (_, Outcome::Reloaded(read)) => said(NoticeKind::Done, reload_line(read), None),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Error, ErrorCode};

    fn refused() -> Error {
        Error::Rpc {
            code: ErrorCode::BadRequest,
            message: "no".to_string(),
        }
    }

    fn name() -> String {
        "couch".to_string()
    }

    fn put() -> Request {
        Request::Put {
            name: name(),
            toml: String::new(),
            identify: None,
        }
    }

    fn rename(rename: bool) -> Request {
        let (from, to, toml) = ("den".to_string(), name(), String::new());
        if rename {
            Request::Rename { from, to, toml }
        } else {
            Request::Copy { from, to, toml }
        }
    }

    #[test]
    fn a_refusal_is_one_sentence_for_each_kind_of_request_with_the_daemon_s_reason() {
        let select = Request::Select {
            setup: name(),
            node: "mux".to_string(),
            choice: "assist".to_string(),
        };
        let mut said = Vec::new();
        for request in [
            put(),
            Request::Start(name()),
            Request::Stop(name()),
            Request::Update(name()),
            Request::Cost(name()),
            select,
            rename(false),
            rename(true),
            Request::Delete(name()),
            Request::Identify("address:aa".to_string()),
            Request::Forget("address:aa".to_string()),
            Request::Reload,
        ] {
            let notice = notice(&request, &Outcome::Refused(refused())).expect("a refusal is said");
            assert_eq!(notice.kind, NoticeKind::Refused);
            assert_eq!(notice.title, request.refusal());
            assert_eq!(notice.reason.as_deref(), Some("no (bad-request)"));
            assert_eq!(
                notice.line(),
                format!("{}: no (bad-request)", request.refusal())
            );
            said.push(notice.title);
        }
        // Each kind has a sentence of its own.
        let mut sentences = said.clone();
        sentences.sort();
        sentences.dedup();
        assert_eq!(sentences.len(), said.len());
        assert_eq!(said[0], "The change to 'couch' couldn't be kept");
    }

    #[test]
    fn what_was_kept_and_what_restarted_are_said_and_the_rest_shows_for_itself() {
        let untaken = notice(&put(), &Outcome::Untaken(refused())).unwrap();
        assert_eq!(untaken.kind, NoticeKind::Partial);
        assert!(
            untaken
                .title
                .starts_with("The change to 'couch' was kept, but")
        );
        let half = notice(&rename(true), &Outcome::HalfRenamed(refused())).unwrap();
        assert_eq!(half.kind, NoticeKind::Partial);
        assert_eq!(half.title, "'couch' is kept, but 'den' couldn't be deleted");
        let restarted = notice(&put(), &Outcome::Restarted { start: 2 }).unwrap();
        assert_eq!(
            (restarted.kind, restarted.line().as_str()),
            (NoticeKind::Done, "'couch' restarted to take the change")
        );
        let updated = |disruptive| {
            notice(&Request::Update(name()), &Outcome::Updated { disruptive })
                .unwrap()
                .title
        };
        assert_eq!(updated(true), "'couch' restarted with its profile");
        assert_eq!(updated(false), "'couch' took its profile up as it runs");
        // Done, and to be seen: nothing is said.
        assert_eq!(notice(&put(), &Outcome::Done), None);
        assert_eq!(notice(&Request::Start(name()), &Outcome::Done), None);
        assert_eq!(
            notice(&Request::Cost(name()), &Outcome::Cost { disruptive: true }),
            None
        );
    }

    #[test]
    fn a_reload_says_what_it_found() {
        let read = |changed: &[&str], removed: &[&str], updating: &[&str]| {
            let names = |names: &[&str]| names.iter().map(|name| (*name).to_string()).collect();
            reload_line(&ReloadReport {
                changed: names(changed),
                removed: names(removed),
                wrong: Vec::new(),
                updating: names(updating),
            })
        };
        assert_eq!(read(&[], &[], &[]), "Nothing changed on disk");
        assert_eq!(read(&["couch"], &[], &[]), "Profiles: 1 read again");
        assert_eq!(
            read(&["couch", "den"], &["loft"], &["couch"]),
            "Profiles: 2 read again, 1 gone, 1 running updated"
        );
        let done = notice(
            &Request::Reload,
            &Outcome::Reloaded(ReloadReport::default()),
        )
        .unwrap();
        assert_eq!(done.line(), "Nothing changed on disk");
    }
}
