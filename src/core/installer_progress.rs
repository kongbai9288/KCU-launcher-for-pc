//! Installer progress data layer (round 097).
//!
//! The nine installer design pages are input anchors only. This module does not
//! read, copy or edit any HTML: it supplies the three fields those pages lack —
//! a progress bar value, an install percentage, and the current install file
//! name — as real computed values that a renderer can bind to.

use crate::core::diagnostics::diag_line;
use crate::core::envelope::{Envelope, Kind};
use crate::core::robust;
use anyhow::Result;
use serde_json::{from_str, json, to_string, Map, Value};
use std::fs;
use std::path::Path;

pub const INSTALLER_PROGRESS_FILE: &str = "installer-progress.json";
pub const TMP_SUFFIX: &str = ".tmp";
pub const DEFAULT_STATE: &str = r#"{"schema":1,"phase":"guide","showcase":"ai","files":[]}"#;
pub const MAX_FILE_BYTES: usize = 64 * 1024;
pub const MAX_FILES: usize = 64;
pub const MAX_NAME_BYTES: usize = robust::MAX_ID_BYTES;
pub const BAR_MAX: u16 = 10_000;
pub const BAR_TEXT_MAX_WIDTH: usize = 64;
pub const INSTALL_TARGET: &str = "installer.progress";

pub const KNOWN_KEYS: &[&str] = &["schema", "phase", "showcase", "files"];
pub const FILE_KEYS: &[&str] = &["id", "name", "total", "done", "state"];
pub const PHASES: &[&str] = &[
    "guide", "installing", "install_ok", "install_failed",
    "uninstall_wait", "uninstall_ok", "uninstall_failed",
];
pub const SHOWCASES: &[&str] = &["ai", "plugin", "bird"];
pub const FILE_STATES: &[&str] = &["pending", "active", "done", "failed"];

/// Allowed phase changes. Anything outside this table is refused, not coerced.
pub const TRANSITIONS: &[(&str, &str)] = &[
    ("guide", "installing"),
    ("installing", "install_ok"),
    ("installing", "install_failed"),
    ("install_failed", "installing"),
    ("install_ok", "uninstall_wait"),
    ("uninstall_wait", "uninstall_ok"),
    ("uninstall_wait", "uninstall_failed"),
    ("uninstall_failed", "uninstall_wait"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Guide,
    Installing,
    InstallOk,
    InstallFailed,
    UninstallWait,
    UninstallOk,
    UninstallFailed,
}

impl Phase {
    pub fn code(&self) -> &'static str {
        match self {
            Phase::Guide => "guide",
            Phase::Installing => "installing",
            Phase::InstallOk => "install_ok",
            Phase::InstallFailed => "install_failed",
            Phase::UninstallWait => "uninstall_wait",
            Phase::UninstallOk => "uninstall_ok",
            Phase::UninstallFailed => "uninstall_failed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "guide" => Some(Phase::Guide),
            "installing" => Some(Phase::Installing),
            "install_ok" => Some(Phase::InstallOk),
            "install_failed" => Some(Phase::InstallFailed),
            "uninstall_wait" => Some(Phase::UninstallWait),
            "uninstall_ok" => Some(Phase::UninstallOk),
            "uninstall_failed" => Some(Phase::UninstallFailed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Showcase {
    Ai,
    Plugin,
    Bird,
}

impl Showcase {
    pub fn code(&self) -> &'static str {
        match self {
            Showcase::Ai => "ai",
            Showcase::Plugin => "plugin",
            Showcase::Bird => "bird",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "ai" => Some(Showcase::Ai),
            "plugin" => Some(Showcase::Plugin),
            "bird" => Some(Showcase::Bird),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    Pending,
    Active,
    Done,
    Failed,
}

impl FileState {
    pub fn code(&self) -> &'static str {
        match self {
            FileState::Pending => "pending",
            FileState::Active => "active",
            FileState::Done => "done",
            FileState::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pending" => Some(FileState::Pending),
            "active" => Some(FileState::Active),
            "done" => Some(FileState::Done),
            "failed" => Some(FileState::Failed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallFile {
    pub id: String,
    pub name: String,
    pub total: u64,
    pub done: u64,
    pub state: FileState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallerProgress {
    pub phase: Phase,
    pub showcase: Showcase,
    pub files: Vec<InstallFile>,
}

impl Default for InstallerProgress {
    fn default() -> Self {
        InstallerProgress { phase: Phase::Guide, showcase: Showcase::Ai, files: Vec::new() }
    }
}

/// The three user-named fields plus byte totals, in one bindable shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressSnapshot {
    pub bar_basis_points: u16,
    pub bar_text: String,
    pub percent: u8,
    pub percent_tenths: u16,
    pub percent_text: String,
    pub current_file: Option<String>,
    pub done_bytes: u128,
    pub total_bytes: u128,
}

fn degrade(action: &str, reason: &str) -> String {
    diag_line("install", action, "progress", "DEGRADE", reason)
}

fn error_line(action: &str, reason: &str) -> String {
    diag_line("install", action, "progress", "ERROR", reason)
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= robust::MAX_ID_BYTES && !s.chars().any(|c| c.is_control())
}

/// A display name only: never a path, never a traversal, never a URL.
fn valid_name(s: &str) -> bool {
    if s.is_empty() || s.len() > MAX_NAME_BYTES || s == "." || s == ".." {
        return false;
    }
    if s.chars().any(|c| c.is_control()) {
        return false;
    }
    !s.contains('/')
        && !s.contains('\\')
        && !s.contains("..")
        && !s.contains(':')
        && !s.chars().any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
}

fn root_keys_ok(obj: &Map<String, Value>) -> bool {
    obj.keys().all(|k| KNOWN_KEYS.contains(&k.as_str()))
}

fn file_keys_ok(obj: &Map<String, Value>) -> bool {
    obj.keys().all(|k| FILE_KEYS.contains(&k.as_str()))
}

fn parse(raw: &str) -> (InstallerProgress, Vec<String>) {
    let mut lines = Vec::new();
    let value: Value = match from_str(raw) {
        Ok(v) => v,
        Err(_) => {
            lines.push(degrade("load", "not_json"));
            return (InstallerProgress::default(), lines);
        }
    };
    let obj = match value.as_object() {
        Some(o) => o,
        None => {
            lines.push(degrade("load", "root_not_object"));
            return (InstallerProgress::default(), lines);
        }
    };
    if !root_keys_ok(obj) {
        lines.push(degrade("load", "unknown_root_key"));
        return (InstallerProgress::default(), lines);
    }
    if obj.get("schema").and_then(Value::as_u64) != Some(1) {
        lines.push(degrade("load", "schema_not_1"));
        return (InstallerProgress::default(), lines);
    }
    let phase = match obj.get("phase").and_then(Value::as_str).and_then(Phase::parse) {
        Some(p) => p,
        None => {
            lines.push(degrade("load", "phase_unknown"));
            return (InstallerProgress::default(), lines);
        }
    };
    let showcase = match obj.get("showcase").and_then(Value::as_str).and_then(Showcase::parse) {
        Some(s) => s,
        None => {
            lines.push(degrade("load", "showcase_unknown"));
            return (InstallerProgress::default(), lines);
        }
    };
    let arr = match obj.get("files").and_then(Value::as_array) {
        Some(a) => a,
        None => {
            lines.push(degrade("load", "files_not_array"));
            return (InstallerProgress::default(), lines);
        }
    };
    if arr.len() > MAX_FILES {
        lines.push(degrade("load", "files_overflow"));
        return (InstallerProgress::default(), lines);
    }

    let mut files: Vec<InstallFile> = Vec::new();
    for item in arr {
        let fo = match item.as_object() {
            Some(o) => o,
            None => {
                lines.push(degrade("load", "file_not_object"));
                return (InstallerProgress::default(), lines);
            }
        };
        if !file_keys_ok(fo) {
            lines.push(degrade("load", "unknown_file_key"));
            return (InstallerProgress::default(), lines);
        }
        let id = match fo.get("id").and_then(Value::as_str) {
            Some(s) if valid_id(s) => s.to_string(),
            _ => {
                lines.push(degrade("load", "id_invalid"));
                return (InstallerProgress::default(), lines);
            }
        };
        if files.iter().any(|f| f.id == id) {
            lines.push(degrade("load", "id_duplicate"));
            return (InstallerProgress::default(), lines);
        }
        let name = match fo.get("name").and_then(Value::as_str) {
            Some(s) if valid_name(s) => s.to_string(),
            _ => {
                lines.push(degrade("load", "name_invalid"));
                return (InstallerProgress::default(), lines);
            }
        };
        let total = match fo.get("total").and_then(Value::as_u64) {
            Some(t) if t > 0 => t,
            _ => {
                lines.push(degrade("load", "total_zero"));
                return (InstallerProgress::default(), lines);
            }
        };
        let done = match fo.get("done").and_then(Value::as_u64) {
            Some(d) if d <= total => d,
            _ => {
                lines.push(degrade("load", "done_exceeds_total"));
                return (InstallerProgress::default(), lines);
            }
        };
        let state = match fo.get("state").and_then(Value::as_str).and_then(FileState::parse) {
            Some(s) => s,
            None => {
                lines.push(degrade("load", "state_unknown"));
                return (InstallerProgress::default(), lines);
            }
        };
        files.push(InstallFile { id, name, total, done, state });
    }
    (InstallerProgress { phase, showcase, files }, lines)
}

fn serialize(p: &InstallerProgress) -> Result<String> {
    let files: Vec<Value> = p
        .files
        .iter()
        .map(|f| json!({
            "id": f.id,
            "name": f.name,
            "total": f.total,
            "done": f.done,
            "state": f.state.code(),
        }))
        .collect();
    Ok(to_string(&json!({
        "schema": 1,
        "phase": p.phase.code(),
        "showcase": p.showcase.code(),
        "files": files,
    }))?)
}

fn write(root: &Path, p: &InstallerProgress) -> Result<()> {
    let body = serialize(p)?;
    let path = robust::safe_join(root, INSTALLER_PROGRESS_FILE)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = robust::safe_join(root, &format!("{}{}", INSTALLER_PROGRESS_FILE, TMP_SUFFIX))?;
    fs::write(&tmp, body)?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

impl InstallerProgress {
    pub fn open(root: Option<&Path>) -> (InstallerProgress, Vec<String>) {
        let Some(dir) = root else {
            return (InstallerProgress::default(), vec![degrade("load", "in_memory")]);
        };
        let path = match robust::safe_join(dir, INSTALLER_PROGRESS_FILE) {
            Ok(p) => p,
            Err(_) => return (InstallerProgress::default(), vec![degrade("load", "path_rejected")]),
        };
        let (raw, missing) = robust::read_or_default(&path, DEFAULT_STATE);
        if missing {
            return (InstallerProgress::default(), vec![degrade("load", "missing_or_unreadable")]);
        }
        if raw.len() > MAX_FILE_BYTES {
            return (InstallerProgress::default(), vec![degrade("load", "too_large")]);
        }
        parse(&raw)
    }

    pub fn add_file(&mut self, id: &str, name: &str, total: u64) -> bool {
        if !valid_id(id) || !valid_name(name) || total == 0 || self.files.len() >= MAX_FILES {
            return false;
        }
        if self.files.iter().any(|f| f.id == id) {
            return false;
        }
        self.files.push(InstallFile {
            id: id.to_string(),
            name: name.to_string(),
            total,
            done: 0,
            state: FileState::Pending,
        });
        true
    }

    pub fn remove_file(&mut self, id: &str) -> bool {
        let before = self.files.len();
        self.files.retain(|f| f.id != id);
        self.files.len() != before
    }

    pub fn set_phase(&mut self, next: Phase) -> bool {
        let pair = (self.phase.code(), next.code());
        if !TRANSITIONS.contains(&pair) {
            return false;
        }
        self.phase = next;
        if next == Phase::Installing {
            self.activate_first_pending();
        }
        true
    }

    pub fn set_showcase(&mut self, sc: Showcase) -> bool {
        if self.phase != Phase::Installing {
            return false;
        }
        self.showcase = sc;
        true
    }

    fn activate_first_pending(&mut self) {
        if self.files.iter().any(|f| f.state == FileState::Active) {
            return;
        }
        if let Some(f) = self.files.iter_mut().find(|f| f.state == FileState::Pending) {
            f.state = FileState::Active;
        }
    }

    /// Advance one file. Bytes are clamped to its total; no overflow, no silent wrap.
    pub fn advance(&mut self, id: &str, bytes: u64) -> bool {
        if self.phase != Phase::Installing || bytes == 0 {
            return false;
        }
        let Some(f) = self.files.iter_mut().find(|f| f.id == id) else {
            return false;
        };
        if matches!(f.state, FileState::Done | FileState::Failed) {
            return false;
        }
        f.done = f.done.saturating_add(bytes).min(f.total);
        f.state = if f.done == f.total { FileState::Done } else { FileState::Active };
        if f.state == FileState::Done {
            self.activate_first_pending();
        }
        true
    }

    pub fn fail_file(&mut self, id: &str) -> bool {
        let Some(f) = self.files.iter_mut().find(|f| f.id == id) else {
            return false;
        };
        if f.state == FileState::Done {
            return false;
        }
        f.state = FileState::Failed;
        true
    }

    pub fn finish(&mut self) -> bool {
        if self.files.is_empty() || self.files.iter().any(|f| f.state != FileState::Done) {
            return false;
        }
        self.set_phase(Phase::InstallOk)
    }

    pub fn fail(&mut self) -> bool {
        self.set_phase(Phase::InstallFailed)
    }

    pub fn total_bytes(&self) -> u128 {
        self.files.iter().map(|f| f.total as u128).sum()
    }

    pub fn done_bytes(&self) -> u128 {
        self.files.iter().map(|f| f.done.min(f.total) as u128).sum()
    }

    /// Progress bar value, byte-weighted across the whole queue: 0..=10000.
    pub fn bar_basis_points(&self) -> u16 {
        let total = self.total_bytes();
        if total == 0 {
            return 0;
        }
        let done = self.done_bytes().min(total);
        ((done * BAR_MAX as u128 / total).min(BAR_MAX as u128)) as u16
    }

    /// Install percentage, integer part: 0..=100.
    pub fn percent(&self) -> u8 {
        (self.bar_basis_points() / 100) as u8
    }

    /// Install percentage with one decimal: 0..=1000.
    pub fn percent_tenths(&self) -> u16 {
        self.bar_basis_points() / 10
    }

    pub fn percent_text(&self) -> String {
        let t = self.percent_tenths();
        format!("{}.{}%", t / 10, t % 10)
    }

    /// A text progress bar the renderer can show without any HTML change.
    pub fn bar_text(&self, width: usize) -> String {
        let w = width.clamp(1, BAR_TEXT_MAX_WIDTH);
        let filled = (self.bar_basis_points() as usize * w / BAR_MAX as usize).min(w);
        format!("[{}{}] {}", "#".repeat(filled), ".".repeat(w - filled), self.percent_text())
    }

    /// The install file name currently shown next to the bar.
    pub fn current_file(&self) -> Option<&str> {
        self.files
            .iter()
            .find(|f| matches!(f.state, FileState::Active | FileState::Pending))
            .map(|f| f.name.as_str())
    }

    pub fn file_names(&self) -> Vec<&str> {
        self.files.iter().map(|f| f.name.as_str()).collect()
    }

    pub fn snapshot(&self) -> ProgressSnapshot {
        ProgressSnapshot {
            bar_basis_points: self.bar_basis_points(),
            bar_text: self.bar_text(20),
            percent: self.percent(),
            percent_tenths: self.percent_tenths(),
            percent_text: self.percent_text(),
            current_file: self.current_file().map(|s| s.to_string()),
            done_bytes: self.done_bytes(),
            total_bytes: self.total_bytes(),
        }
    }

    pub fn persist(&self, root: Option<&Path>) -> Vec<String> {
        let Some(dir) = root else { return vec![error_line("persist", "no_root")] };
        match write(dir, self) {
            Ok(()) => Vec::new(),
            Err(e) => vec![error_line("persist", &e.to_string())],
        }
    }

    /// File names never enter the event payload; only derived numbers do.
    pub fn change_event(&self) -> Envelope {
        let bar = self.bar_basis_points().to_string();
        let percent = self.percent().to_string();
        let files = self.files.len().to_string();
        let done = self.done_bytes().to_string();
        Envelope::new(Kind::Event, INSTALL_TARGET)
            .with("phase", self.phase.code())
            .with("bar", &bar)
            .with("percent", &percent)
            .with("files", &files)
            .with("done", &done)
    }
}

pub fn reset(root: Option<&Path>) -> Vec<String> {
    InstallerProgress::default().persist(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::settings_io::PROTECTED_FILES;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SEQ: AtomicUsize = AtomicUsize::new(0);

    fn tmp() -> std::path::PathBuf {
        let n = SEQ.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("kcu097-{}-{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&p);
        p
    }

    fn queue() -> InstallerProgress {
        let mut p = InstallerProgress::default();
        assert!(p.add_file("a", "core.pack", 100));
        assert!(p.add_file("b", "assets.pack", 300));
        p
    }

    #[test]
    fn default_state_literal_is_unchanged() {
        assert_eq!(DEFAULT_STATE, r#"{"schema":1,"phase":"guide","showcase":"ai","files":[]}"#);
        let v: Value = from_str(DEFAULT_STATE).unwrap();
        assert_eq!(v.as_object().unwrap().len(), 4);
        assert_eq!(KNOWN_KEYS.len(), 4);
        assert_eq!(FILE_KEYS.len(), 5);
        assert_eq!(PHASES.len(), 7);
        assert_eq!(SHOWCASES.len(), 3);
        assert_eq!(FILE_STATES.len(), 4);
    }

    #[test]
    fn empty_queue_has_zero_progress_and_no_current_file() {
        let p = InstallerProgress::default();
        assert_eq!(p.total_bytes(), 0);
        assert_eq!(p.done_bytes(), 0);
        assert_eq!(p.bar_basis_points(), 0);
        assert_eq!(p.percent(), 0);
        assert_eq!(p.percent_tenths(), 0);
        assert_eq!(p.percent_text(), "0.0%");
        assert_eq!(p.current_file(), None);
        assert_eq!(p.bar_text(10), "[..........] 0.0%");
    }

    #[test]
    fn half_progress_is_exactly_fifty_percent() {
        let mut p = queue();
        assert!(p.set_phase(Phase::Installing));
        assert!(p.advance("a", 100));
        assert_eq!(p.bar_basis_points(), 2500);
        assert_eq!(p.percent(), 25);
        assert_eq!(p.percent_text(), "25.0%");
        assert!(p.advance("b", 100));
        assert_eq!(p.bar_basis_points(), 5000);
        assert_eq!(p.percent(), 50);
        assert_eq!(p.percent_tenths(), 500);
        assert_eq!(p.percent_text(), "50.0%");
        assert_eq!(p.bar_text(10), "[#####.....] 50.0%");
    }

    #[test]
    fn progress_is_byte_weighted_not_file_count_weighted() {
        let mut p = InstallerProgress::default();
        assert!(p.add_file("small", "small.bin", 10));
        assert!(p.add_file("large", "large.bin", 990));
        assert!(p.set_phase(Phase::Installing));
        assert!(p.advance("small", 10));
        assert_eq!(p.bar_basis_points(), 100);
        assert_eq!(p.percent(), 1);
        assert_eq!(p.percent_tenths(), 10);
        assert_eq!(p.percent_text(), "1.0%");
        // 按文件数加权会误报 50%；按字节加权才是 1%。
        assert_ne!(p.percent(), 50);
        assert!(p.advance("large", 990));
        assert_eq!(p.bar_basis_points(), 10000);
        assert_eq!(p.percent(), 100);
    }

    #[test]
    fn current_file_is_the_install_file_name_and_switches_when_done() {
        let mut p = queue();
        assert_eq!(p.current_file(), Some("core.pack"));
        assert!(p.set_phase(Phase::Installing));
        assert_eq!(p.current_file(), Some("core.pack"));
        assert!(p.advance("a", 100));
        assert_eq!(p.current_file(), Some("assets.pack"));
        assert!(p.advance("b", 300));
        assert_eq!(p.current_file(), None);
        assert_eq!(p.file_names(), vec!["core.pack", "assets.pack"]);
    }

    #[test]
    fn advance_clamps_and_never_wraps() {
        let mut p = queue();
        assert!(p.set_phase(Phase::Installing));
        assert!(p.advance("a", u64::MAX));
        assert_eq!(p.files[0].done, 100);
        assert_eq!(p.files[0].state, FileState::Done);
        assert!(!p.advance("a", 1));
        assert!(p.advance("b", 300));
        assert_eq!(p.bar_basis_points(), 10000);
        assert_eq!(p.percent(), 100);
        assert_eq!(p.percent_text(), "100.0%");
        assert_eq!(p.bar_text(4), "[####] 100.0%");
    }

    #[test]
    fn snapshot_carries_all_three_named_fields() {
        let mut p = queue();
        assert!(p.set_phase(Phase::Installing));
        assert!(p.advance("a", 50));
        let s = p.snapshot();
        assert_eq!(s.bar_basis_points, 1250);
        assert_eq!(s.percent, 12);
        assert_eq!(s.percent_tenths, 125);
        assert_eq!(s.percent_text, "12.5%");
        assert_eq!(s.current_file.as_deref(), Some("core.pack"));
        assert_eq!(s.done_bytes, 50);
        assert_eq!(s.total_bytes, 400);
        assert!(s.bar_text.starts_with('['));
        assert!(s.bar_text.ends_with("12.5%"));
    }

    #[test]
    fn bar_text_width_is_bounded() {
        let p = InstallerProgress::default();
        assert_eq!(p.bar_text(0), "[.] 0.0%");
        assert_eq!(p.bar_text(1000), format!("[{}] 0.0%", ".".repeat(BAR_TEXT_MAX_WIDTH)));
    }

    #[test]
    fn transitions_reject_unlisted_changes() {
        let mut p = InstallerProgress::default();
        assert!(!p.set_phase(Phase::InstallOk));
        assert!(p.set_phase(Phase::Installing));
        assert!(!p.set_phase(Phase::UninstallWait));
        assert!(p.set_showcase(Showcase::Ai));
        assert!(p.set_showcase(Showcase::Plugin));
        assert_eq!(p.showcase.code(), "plugin");
        assert!(p.set_phase(Phase::InstallFailed));
        assert!(p.set_phase(Phase::Installing));
        assert_eq!(TRANSITIONS.len(), 8);
    }

    #[test]
    fn finish_requires_every_file_done() {
        let mut p = queue();
        assert!(p.set_phase(Phase::Installing));
        assert!(!p.finish());
        assert!(p.advance("a", 100));
        assert!(!p.finish());
        assert!(p.advance("b", 300));
        assert!(p.finish());
        assert_eq!(p.phase, Phase::InstallOk);
    }

    #[test]
    fn fail_and_retry_paths_are_explicit() {
        let mut p = queue();
        assert!(p.set_phase(Phase::Installing));
        assert!(p.fail());
        assert_eq!(p.phase, Phase::InstallFailed);
        assert!(p.set_phase(Phase::Installing));
        assert!(p.fail_file("a"));
        assert_eq!(p.current_file(), Some("assets.pack"));
    }

    #[test]
    fn event_never_carries_file_names() {
        let mut p = queue();
        assert!(p.set_phase(Phase::Installing));
        assert!(p.advance("a", 40));
        let e = p.change_event();
        assert_eq!(e.target, INSTALL_TARGET);
        assert_eq!(e.field("phase"), Some("installing"));
        assert_eq!(e.field("bar"), Some("1000"));
        assert_eq!(e.field("percent"), Some("10"));
        assert_eq!(e.field("done"), Some("40"));
        assert!(e.field("name").is_none());
        let js = e.to_json_string().unwrap();
        assert!(!js.contains("core.pack"));
        assert!(!js.contains("assets.pack"));
    }

    #[test]
    fn bad_inputs_degrade_to_default() {
        let cases = [
            "not-json",
            "[]",
            r#"{"schema":1,"phase":"guide","showcase":"ai","files":[],"extra":1}"#,
            r#"{"schema":2,"phase":"guide","showcase":"ai","files":[]}"#,
            r#"{"schema":1,"phase":"nope","showcase":"ai","files":[]}"#,
            r#"{"schema":1,"phase":"guide","showcase":"nope","files":[]}"#,
            r#"{"schema":1,"phase":"guide","showcase":"ai","files":{}}"#,
            r#"{"schema":1,"phase":"guide","showcase":"ai","files":[1]}"#,
            r#"{"schema":1,"phase":"guide","showcase":"ai","files":[{"id":"a","name":"a.bin","total":0,"done":0,"state":"pending"}]}"#,
            r#"{"schema":1,"phase":"guide","showcase":"ai","files":[{"id":"a","name":"a.bin","total":10,"done":11,"state":"pending"}]}"#,
            r#"{"schema":1,"phase":"guide","showcase":"ai","files":[{"id":"a","name":"../a.bin","total":10,"done":0,"state":"pending"}]}"#,
            r#"{"schema":1,"phase":"guide","showcase":"ai","files":[{"id":"a","name":"a.bin","total":10,"done":0,"state":"nope"}]}"#,
        ];
        for raw in cases {
            let (p, lines) = parse(raw);
            assert_eq!(p, InstallerProgress::default(), "raw={}", raw);
            assert_eq!(lines.len(), 1, "raw={}", raw);
            assert!(lines[0].contains("DEGRADE"), "raw={}", raw);
        }
        assert_eq!(cases.len(), 12);
    }

    #[test]
    fn duplicate_ids_and_overflow_are_rejected() {
        let dup = r#"{"schema":1,"phase":"guide","showcase":"ai","files":[
            {"id":"a","name":"a.bin","total":1,"done":0,"state":"pending"},
            {"id":"a","name":"b.bin","total":1,"done":0,"state":"pending"}]}"#;
        let (p, lines) = parse(dup);
        assert_eq!(p, InstallerProgress::default());
        assert!(lines[0].contains("id_duplicate"));
        let mut p = InstallerProgress::default();
        for i in 0..MAX_FILES {
            assert!(p.add_file(&format!("id{}", i), &format!("f{}.bin", i), 1));
        }
        assert!(!p.add_file("overflow", "x.bin", 1));
        assert!(!p.add_file("bad", "../x", 1));
        assert!(!p.add_file("bad", "x.bin", 0));
    }

    #[test]
    fn roundtrip_is_atomic_and_keeps_names_local() {
        let root = tmp();
        let mut p = queue();
        assert!(p.set_phase(Phase::Installing));
        assert!(p.advance("a", 60));
        assert!(p.persist(Some(&root)).is_empty());
        let (q, lines) = InstallerProgress::open(Some(&root));
        assert!(lines.is_empty(), "lines={:?}", lines);
        assert_eq!(q, p);
        assert_eq!(q.current_file(), Some("core.pack"));
        assert_eq!(q.percent_text(), "15.0%");
        assert!(!root.join(format!("{}{}", INSTALLER_PROGRESS_FILE, TMP_SUFFIX)).exists());
        assert!(root.join(INSTALLER_PROGRESS_FILE).exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn protected_files_are_not_touched() {
        assert!(!PROTECTED_FILES.contains(&INSTALLER_PROGRESS_FILE));
        let root = tmp();
        let p = InstallerProgress::default();
        assert!(p.persist(Some(&root)).is_empty());
        for name in PROTECTED_FILES {
            assert!(!root.join(name).exists(), "protected={}", name);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn open_handles_missing_and_in_memory() {
        let (p, lines) = InstallerProgress::open(None);
        assert_eq!(p, InstallerProgress::default());
        assert!(lines[0].contains("in_memory"));
        let root = tmp();
        let (p2, lines2) = InstallerProgress::open(Some(&root));
        assert_eq!(p2, InstallerProgress::default());
        assert!(lines2[0].contains("missing_or_unreadable"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_file_recomputes_progress() {
        let mut p = queue();
        assert!(p.set_phase(Phase::Installing));
        assert!(p.advance("a", 100));
        assert_eq!(p.percent(), 25);
        assert!(p.remove_file("a"));
        assert_eq!(p.total_bytes(), 300);
        assert_eq!(p.done_bytes(), 0);
        assert_eq!(p.percent(), 0);
        assert!(!p.remove_file("a"));
    }
}
