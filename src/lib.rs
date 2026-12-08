#![forbid(unsafe_code)]
//! SigmaOS-concurrent-login — simultaneous session audit.
//!
//! Detects multiple concurrent graphical/SSH sessions per user,
//! seat sharing violations, and login storms (many sessions in a
//! short window) via `loginctl`/`who`/`w` backends.

use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub id: String,
    pub uid: u32,
    pub user: String,
    pub seat: Option<String>,
    pub tty: Option<String>,
    pub service: Option<String>,
    pub type_: Option<String>,
    pub remote: Option<String>,
}

/// Parse `loginctl list-sessions --no-legend` (id uid user seat tty).
pub fn parse_sessions(text: &str) -> Vec<SessionInfo> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 3 {
                return None;
            }
            Some(SessionInfo {
                id: f[0].to_string(),
                uid: f[1].parse().unwrap_or(0),
                user: f[2].to_string(),
                seat: f.get(3).map(|s| s.to_string()).filter(|s| s != "-"),
                tty: f.get(4).map(|s| s.to_string()).filter(|s| s != "-"),
                service: None,
                type_: None,
                remote: None,
            })
        })
        .collect()
}

/// Group sessions by user.
pub fn by_user(sessions: &[SessionInfo]) -> BTreeMap<String, Vec<&SessionInfo>> {
    let mut m: BTreeMap<String, Vec<&SessionInfo>> = BTreeMap::new();
    for s in sessions {
        m.entry(s.user.clone()).or_default().push(s);
    }
    m
}

/// Users with >1 concurrent session.
pub fn concurrent_users(sessions: &[SessionInfo]) -> Vec<(String, usize)> {
    by_user(sessions)
        .into_iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(u, v)| (u, v.len()))
        .collect()
}

/// Same-seat conflicts: two different users on one seat.
pub fn seat_conflicts(sessions: &[SessionInfo]) -> Vec<(String, Vec<String>)> {
    let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for s in sessions {
        if let Some(seat) = &s.seat {
            m.entry(seat.clone()).or_default().push(s.user.clone());
        }
    }
    m.into_iter()
        .filter(|(_, users)| {
            let mut u = users.clone();
            u.sort();
            u.dedup();
            u.len() > 1
        })
        .collect()
}

/// Login storm: >threshold sessions created within window (caller
/// supplies timestamps; here we count total as proxy).
pub fn storm_check(sessions: &[SessionInfo], threshold: usize) -> bool {
    sessions.len() > threshold
}

/// Remote (SSH) session count.
pub fn remote_sessions(sessions: &[SessionInfo]) -> usize {
    sessions
        .iter()
        .filter(|s| s.service.as_deref() == Some("sshd"))
        .count()
}

/// `loginctl list-sessions` backend.
pub fn list_sessions() -> Result<Vec<SessionInfo>, String> {
    let out = std::process::Command::new("loginctl")
        .args(["list-sessions", "--no-legend"])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("loginctl failed".into());
    }
    Ok(parse_sessions(&String::from_utf8_lossy(&out.stdout)))
}

/// `who` backend: user tty time host.
pub fn parse_who(text: &str) -> Vec<(String, String, String)> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 2 {
                return None;
            }
            Some((
                f[0].to_string(),
                f[1].to_string(),
                f.get(4).map(|s| s.to_string()).unwrap_or_default(),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_sessions_basic() {
        let t = "3 1000 alice seat0 tty2\n4 1000 alice - pts/0\n5 0 root seat0 tty1\n";
        let v = parse_sessions(t);
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].seat.as_deref(), Some("seat0"));
        assert_eq!(v[1].seat, None);
    }

    #[test]
    fn concurrent_detection() {
        let s = parse_sessions("1 1000 a seat0 tty1\n2 1000 a - pts/0\n3 1001 b - pts/1\n");
        let c = concurrent_users(&s);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].0, "a");
        assert_eq!(c[0].1, 2);
    }

    #[test]
    fn t_seat_conflicts() {
        let s = parse_sessions("1 1000 alice seat0 tty1\n2 1001 bob seat0 tty2\n");
        let c = seat_conflicts(&s);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].0, "seat0");
    }

    #[test]
    fn storm_threshold() {
        let s = parse_sessions("1 1 a - t1\n2 1 b - t2\n3 1 c - t3\n");
        assert!(storm_check(&s, 2));
        assert!(!storm_check(&s, 5));
    }
}
