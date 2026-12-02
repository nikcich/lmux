use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct Note {
    pub id: u64,
    pub tab: u64,
    pub ws: String,
    pub title: String,
    pub body: String,
    pub at: Instant,
    pub read: bool,
}

#[derive(Default)]
pub struct Store {
    notes: Vec<Note>,
    next: u64,
}

const MAX_NOTES: usize = 100;
const DEDUPE: Duration = Duration::from_millis(1500);

impl Store {
    pub fn add(&mut self, tab: u64, ws: &str, title: &str, body: &str, read: bool) -> Option<u64> {
        if let Some(last) = self.notes.iter().rev().find(|n| n.tab == tab) {
            if last.title == title && last.body == body && last.at.elapsed() < DEDUPE {
                return None;
            }
        }
        self.next += 1;
        let id = self.next;
        self.notes.push(Note { id, tab, ws: ws.to_string(), title: title.to_string(), body: body.to_string(), at: Instant::now(), read });
        if self.notes.len() > MAX_NOTES {
            self.notes.remove(0);
        }
        Some(id)
    }

    pub fn all(&self) -> impl Iterator<Item = &Note> {
        self.notes.iter().rev()
    }

    pub fn get(&self, id: u64) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    pub fn unread_tab(&self, tab: u64) -> usize {
        self.notes.iter().filter(|n| n.tab == tab && !n.read).count()
    }

    pub fn unread_ws(&self, ws: &str) -> usize {
        self.notes.iter().filter(|n| n.ws == ws && !n.read).count()
    }

    pub fn total_unread(&self) -> usize {
        self.notes.iter().filter(|n| !n.read).count()
    }

    pub fn latest_unread_ws(&self, ws: &str) -> Option<&Note> {
        self.notes.iter().rev().find(|n| n.ws == ws && !n.read)
    }

    pub fn latest_unread(&self) -> Option<&Note> {
        self.notes.iter().rev().find(|n| !n.read)
    }

    pub fn mark_tab_read(&mut self, tab: u64) -> bool {
        let mut changed = false;
        for n in self.notes.iter_mut().filter(|n| n.tab == tab && !n.read) {
            n.read = true;
            changed = true;
        }
        changed
    }

    pub fn mark_all_read(&mut self) -> bool {
        let had = self.total_unread() > 0;
        for n in &mut self.notes {
            n.read = true;
        }
        had
    }

    pub fn retain_tabs(&mut self, live: &std::collections::HashSet<u64>) {
        self.notes.retain(|n| live.contains(&n.tab));
    }

    pub fn drop_ws(&mut self, ws: &str) {
        self.notes.retain(|n| n.ws != ws);
    }
}

pub fn ago(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..=4 => "now".into(),
        5..=59 => format!("{s}s ago"),
        60..=3599 => format!("{}m ago", s / 60),
        3600..=86399 => format!("{}h ago", s / 3600),
        _ => format!("{}d ago", s / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_unread_per_tab_and_workspace() {
        let mut s = Store::default();
        s.add(1, "ws0", "Claude", "waiting", false).unwrap();
        s.add(2, "ws0", "Claude", "done", false).unwrap();
        s.add(3, "ws1", "Build", "failed", false).unwrap();
        assert_eq!(s.unread_tab(1), 1);
        assert_eq!(s.unread_ws("ws0"), 2);
        assert_eq!(s.unread_ws("ws1"), 1);
        assert_eq!(s.total_unread(), 3);
        assert_eq!(s.latest_unread().unwrap().body, "failed");
        assert_eq!(s.latest_unread_ws("ws0").unwrap().body, "done");
        assert!(s.mark_tab_read(2));
        assert!(!s.mark_tab_read(2));
        assert_eq!(s.unread_ws("ws0"), 1);
        assert_eq!(s.latest_unread_ws("ws0").unwrap().body, "waiting");
        assert!(s.mark_all_read());
        assert_eq!(s.total_unread(), 0);
        assert!(!s.mark_all_read());
    }

    #[test]
    fn dedupes_repeats_and_caps_history() {
        let mut s = Store::default();
        assert!(s.add(1, "w", "t", "b", false).is_some());
        assert!(s.add(1, "w", "t", "b", false).is_none());
        assert!(s.add(1, "w", "t", "different", false).is_some());
        assert!(s.add(2, "w", "t", "b", false).is_some());
        for i in 0..150 {
            s.add(9, "w", "t", &format!("n{i}"), true);
        }
        assert_eq!(s.all().count(), MAX_NOTES);
    }

    #[test]
    fn read_on_arrival_and_cleanup() {
        let mut s = Store::default();
        let id = s.add(1, "w", "t", "seen", true).unwrap();
        assert_eq!(s.unread_tab(1), 0);
        assert!(s.get(id).unwrap().read);
        s.add(1, "w", "t", "new", false);
        s.add(2, "other", "t", "x", false);
        let live: std::collections::HashSet<u64> = [2u64].into_iter().collect();
        s.retain_tabs(&live);
        assert_eq!(s.all().count(), 1);
        s.drop_ws("other");
        assert_eq!(s.all().count(), 0);
    }

    #[test]
    fn formats_relative_time() {
        assert_eq!(ago(Duration::from_secs(1)), "now");
        assert_eq!(ago(Duration::from_secs(30)), "30s ago");
        assert_eq!(ago(Duration::from_secs(180)), "3m ago");
        assert_eq!(ago(Duration::from_secs(7300)), "2h ago");
        assert_eq!(ago(Duration::from_secs(200_000)), "2d ago");
    }
}
