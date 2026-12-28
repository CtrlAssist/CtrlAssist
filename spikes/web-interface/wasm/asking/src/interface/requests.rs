//! What `asking.rs` names of the model's requests, and no more.

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lane {
    Profile(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Start(String),
}

impl Request {
    pub fn lane(&self) -> Option<Lane> {
        let Self::Start(name) = self;
        Some(Lane::Profile(name.clone()))
    }

    pub fn is_stop(&self) -> bool {
        false
    }

    pub fn ends_with_its_setup(&self) -> bool {
        true
    }

    pub fn is_carried_by(&self, _next: &Self) -> bool {
        false
    }
}
