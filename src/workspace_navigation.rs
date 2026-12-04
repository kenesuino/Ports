//! Navigation owns scopes, never processes. Session ages use monotonic time.

use crate::profiles::{TerminalProfile, WorkspaceProfile};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Instant;

pub const OTHER: &str = "@other";

/// Lightweight snapshot of a live session used for workspace navigation/tree derivation.
#[derive(Debug, Clone)]
pub struct NavSession {
    pub id: String,
    pub profile_id: String,
    pub definition_id: String,
    pub instance_id: String,
    pub state: String,
}

#[derive(Debug, Clone)]
pub struct WorkspaceNavigation {
    pub loaded: Vec<String>,
    pub selected: String,
    pub last_active: HashMap<String, String>,
}

impl Default for WorkspaceNavigation {
    fn default() -> Self {
        Self::new(Vec::new(), OTHER)
    }
}

impl WorkspaceNavigation {
    pub fn new(loaded: Vec<String>, selected: &str) -> Self {
        let mut seen = HashSet::new();
        let deduped: Vec<String> = loaded
            .into_iter()
            .filter(|id| seen.insert(id.clone()))
            .collect();
        let selected = if deduped.iter().any(|id| id == selected) {
            selected.to_owned()
        } else {
            OTHER.to_owned()
        };
        Self {
            loaded: deduped,
            selected,
            last_active: HashMap::new(),
        }
    }

    pub fn load(&mut self, identifier: &str) {
        if !self.loaded.iter().any(|id| id == identifier) {
            self.loaded.push(identifier.to_owned());
        }
        self.select(identifier);
    }

    pub fn unpin(&mut self, identifier: &str) {
        self.loaded.retain(|id| id != identifier);
        if self.selected == identifier {
            self.selected = OTHER.to_owned();
        }
    }

    pub fn select(&mut self, identifier: &str) {
        if self.loaded.iter().any(|id| id == identifier) {
            self.selected = identifier.to_owned();
        } else {
            self.selected = OTHER.to_owned();
        }
    }

    pub fn scope(&self, profile_id: &str) -> String {
        if self.loaded.iter().any(|id| id == profile_id) {
            profile_id.to_owned()
        } else {
            OTHER.to_owned()
        }
    }

    pub fn visible<'a>(&self, sessions: &'a [NavSession]) -> Vec<&'a NavSession> {
        sessions
            .iter()
            .filter(|s| self.scope(&s.profile_id) == self.selected)
            .collect()
    }

    pub fn remember(&mut self, session: Option<&NavSession>) {
        if let Some(s) = session {
            let sc = self.scope(&s.profile_id);
            self.last_active.insert(sc, s.id.clone());
        }
    }

    pub fn active<'a>(&self, sessions: &'a [NavSession]) -> Option<&'a NavSession> {
        let vis = self.visible(sessions);
        if let Some(target_id) = self.last_active.get(&self.selected)
            && let Some(found) = vis.iter().find(|s| &s.id == target_id)
        {
            return Some(*found);
        }
        vis.first().copied()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn reordered(
        &self,
        sessions: &[NavSession],
        identifiers: &[String],
    ) -> Result<Vec<String>, String> {
        let visible_ids: HashSet<&str> =
            self.visible(sessions).iter().map(|s| s.id.as_str()).collect();
        let req_ids: HashSet<&str> = identifiers.iter().map(|s| s.as_str()).collect();
        if req_ids.len() != identifiers.len() || req_ids != visible_ids {
            return Err("Tab reorder does not match visible sessions".to_owned());
        }
        let mut replacement = identifiers.iter();
        let mut out = Vec::with_capacity(sessions.len());
        for s in sessions {
            if visible_ids.contains(s.id.as_str()) {
                if let Some(next_id) = replacement.next() {
                    out.push(next_id.clone());
                }
            } else {
                out.push(s.id.clone());
            }
        }
        Ok(out)
    }
}

#[derive(Debug, Clone)]
pub struct RowEntry {
    pub key: String,
    pub definition: Option<TerminalProfile>,
    pub session_id: Option<String>,
    pub state: String,
    pub instance_id: String,
    pub group: String,
}

pub fn derive_rows(profile: Option<&WorkspaceProfile>, sessions: &[NavSession]) -> Vec<RowEntry> {
    let Some(profile) = profile else {
        return sessions
            .iter()
            .enumerate()
            .map(|(i, s)| RowEntry {
                key: format!("loose:{}", if s.id.is_empty() { i.to_string() } else { s.id.clone() }),
                definition: None,
                session_id: Some(s.id.clone()),
                state: s.state.clone(),
                instance_id: String::new(),
                group: "Open terminals".to_owned(),
            })
            .collect();
    };

    let matching: Vec<&NavSession> = sessions
        .iter()
        .filter(|s| s.profile_id == profile.id)
        .collect();
    let mut instances = Vec::new();
    let mut seen_inst = HashSet::new();
    for s in &matching {
        if seen_inst.insert(s.instance_id.clone()) {
            instances.push(s.instance_id.clone());
        }
    }
    if instances.is_empty() {
        instances.push(String::new());
    }

    let known_defs: HashSet<&str> = profile.terminals.iter().map(|t| t.id.as_str()).collect();
    let mut rows = Vec::new();
    for (number, instance) in instances.iter().enumerate() {
        let number = number + 1;
        let members: Vec<&NavSession> = matching
            .iter()
            .copied()
            .filter(|s| &s.instance_id == instance)
            .collect();
        let group = if instance.is_empty() {
            "Not started".to_owned()
        } else {
            format!("Instance {number}")
        };

        for definition in &profile.terminals {
            let live: Vec<&NavSession> = members
                .iter()
                .copied()
                .filter(|s| s.definition_id == definition.id)
                .collect();
            if live.is_empty() {
                rows.push(RowEntry {
                    key: format!("{instance}:{}", definition.id),
                    definition: Some(definition.clone()),
                    session_id: None,
                    state: "stopped".to_owned(),
                    instance_id: instance.clone(),
                    group: group.clone(),
                });
            } else {
                for (index, session) in live.into_iter().enumerate() {
                    let key = if index == 0 {
                        format!("{instance}:{}", definition.id)
                    } else {
                        format!("{instance}:{}:{}", definition.id, session.id)
                    };
                    rows.push(RowEntry {
                        key,
                        definition: Some(definition.clone()),
                        session_id: Some(session.id.clone()),
                        state: session.state.clone(),
                        instance_id: instance.clone(),
                        group: group.clone(),
                    });
                }
            }
        }

        for (i, session) in members.iter().enumerate() {
            if !known_defs.contains(session.definition_id.as_str()) {
                rows.push(RowEntry {
                    key: format!(
                        "{instance}:orphan:{}",
                        if session.id.is_empty() {
                            i.to_string()
                        } else {
                            session.id.clone()
                        }
                    ),
                    definition: None,
                    session_id: Some(session.id.clone()),
                    state: session.state.clone(),
                    instance_id: instance.clone(),
                    group: group.clone(),
                });
            }
        }
    }

    rows
}

#[derive(Debug, Default)]
struct AgeState {
    started: Option<Instant>,
    ended: Option<Instant>,
}

/// Monotonic session age tracker; freezes on stop and resets on fresh spawn.
#[derive(Debug, Default)]
pub struct SessionAge {
    inner: Mutex<AgeState>,
}

impl SessionAge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start(&self) {
        if let Ok(mut guard) = self.inner.lock()
            && guard.started.is_none()
            && guard.ended.is_none()
        {
            guard.started = Some(Instant::now());
        }
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.inner.lock()
            && guard.ended.is_none()
        {
            guard.ended = Some(Instant::now());
        }
    }

    pub fn reset(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.started = None;
            guard.ended = None;
        }
    }

    pub fn seconds(&self) -> Option<u64> {
        let guard = self.inner.lock().ok()?;
        let started = guard.started?;
        let end = guard.ended.unwrap_or_else(Instant::now);
        Some(end.saturating_duration_since(started).as_secs())
    }
}

pub fn format_duration(seconds: Option<u64>) -> String {
    let Some(s) = seconds else {
        return "—".to_owned();
    };
    if s < 60 {
        return format!("{s}s");
    }
    if s < 3600 {
        return format!("{}m", s / 60);
    }
    format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_formatting() {
        assert_eq!(format_duration(None), "—");
        assert_eq!(format_duration(Some(0)), "0s");
        assert_eq!(format_duration(Some(42)), "42s");
        assert_eq!(format_duration(Some(720)), "12m");
        assert_eq!(format_duration(Some(7440)), "2h 04m");
    }

    #[test]
    fn subset_reorder_keeps_other_scopes_intact() {
        let mut nav = WorkspaceNavigation::new(vec!["w1".into(), "w2".into()], "w1");
        let sessions = vec![
            NavSession {
                id: "a".into(),
                profile_id: "w1".into(),
                definition_id: "d1".into(),
                instance_id: "i1".into(),
                state: "ready".into(),
            },
            NavSession {
                id: "b".into(),
                profile_id: "w2".into(),
                definition_id: "d2".into(),
                instance_id: "i2".into(),
                state: "ready".into(),
            },
            NavSession {
                id: "c".into(),
                profile_id: "w1".into(),
                definition_id: "d3".into(),
                instance_id: "i1".into(),
                state: "ready".into(),
            },
        ];
        let reordered = nav.reordered(&sessions, &["c".into(), "a".into()]).unwrap();
        assert_eq!(reordered, vec!["c", "b", "a"]);
        nav.unpin("w1");
        assert_eq!(nav.selected, OTHER);
        assert_eq!(nav.scope("w1"), OTHER);
    }
}
