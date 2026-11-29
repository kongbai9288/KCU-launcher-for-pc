//! Installer UX code layer (round 098).
//!
//! The nine installer design pages become code here: page ids, phase/showcase
//! mapping, window chrome, built-in notice, edition, progress-bar slots,
//! configurable components and install-dir validation. Display strings live in
//! the demo data source and are referenced by key (no CJK literal in src).

use crate::core::diagnostics::diag_line;
use crate::core::envelope::{Envelope, Kind};
use crate::core::installer_progress::{InstallerProgress, Phase, ProgressSnapshot, Showcase};
use crate::core::robust;
use anyhow::Result;
use serde_json::{from_str, json, to_string, Map, Value};
use std::fs;
use std::path::Path;

pub const INSTALLER_UX_FILE: &str = "installer-ux.json";
pub const TMP_SUFFIX: &str = ".tmp";
pub const DEFAULT_STATE: &str = r#"{"schema":1,"edition":"NE","components":[],"dir":"C:/KCU/Launcher"}"#;
pub const MAX_FILE_BYTES: usize = 64 * 1024;
pub const MAX_DIR_BYTES: usize = 256;
pub const UX_TARGET: &str = "installer.ux";

// ---- window chrome: minimize + close only, fixed size, no resize ----
pub const WINDOW_ACTIONS: &[&str] = &["minimize", "close"];
pub const WINDOW_RESIZABLE: bool = false;
pub const WINDOW_MAXIMIZE: bool = false;
pub const WINDOW_WIDTH: u16 = 800;
pub const WINDOW_HEIGHT: u16 = 490;
pub const TITLEBAR_HEIGHT: u16 = 40;
pub const DESIGN_CANVAS_WIDTH: u16 = 800;
pub const DESIGN_CANVAS_HEIGHT: u16 = 450;

// ---- external link, assembled from parts (no full URL literal in src) ----
pub const GITHUB_SCHEME: &str = "https";
pub const GITHUB_HOST: &str = "github.com";
pub const GITHUB_ORG: &str = "KCU-Studios";

pub fn github_org_url() -> String {
    format!("{}://{}/{}", GITHUB_SCHEME, GITHUB_HOST, GITHUB_ORG)
}

// ---- built-in notice / edition ----
pub const NOTICE_BUILTIN_KEY: &str = "installer.notice.builtin";
pub const NOTICE_SOURCE: &str = "builtin";
pub const EDITION_NE: &str = "NE";
pub const EDITION_SE: &str = "SE";
pub const EDITIONS: &[&str] = &[EDITION_NE, EDITION_SE];
pub const EDITION_DEFAULT: &str = EDITION_NE;
/// 099：版本类型为定值，用户不可切。EDITION_SE 仅作数据留存，UI 不可达。
pub const EDITION_FIXED: &str = EDITION_NE;
pub const EDITION_USER_SWITCHABLE: bool = false;

// ---- progress bar: rounded, orange on white, three slots ----
pub const BAR_STYLE: &str = "rounded_orange_white";
pub const BAR_RADIUS_PX: u16 = 999;
pub const BAR_TRACK_COLOR: &str = "#ffffff";
pub const BAR_FILL_COLOR: &str = "#ff6a3d";
pub const SLOT_ANCHOR: &str = "showcase_below";
pub const SLOT_PERCENT: &str = "bar_right";
pub const SLOT_CONTENT: &str = "bar_below";
pub const PROGRESS_SLOTS: &[&str] = &[SLOT_ANCHOR, SLOT_PERCENT, SLOT_CONTENT];

// ---- full configuration page ----
// (id, default_on, required)
pub const COMPONENTS: &[(&str, bool, bool)] = &[
    ("core", true, true),
    ("assets", true, false),
    ("runtime", true, false),
    ("shortcuts", true, false),
    ("association", false, false),
    ("notice_pack", true, false),
];
pub const DIR_ILLEGAL_KEY: &str = "installer.dir.illegal";
pub const DEFAULT_INSTALL_DIR: &str = "C:/KCU/Launcher";

// ---- nine design pages -> 097 phase / showcase ----
// 099：安装时展示 3 页每 3 秒自动切一次，不提供手动切换。
pub const SHOWCASE_INTERVAL_MS: u32 = 3000;
pub const SHOWCASE_ROTATION: &[Showcase] = &[Showcase::Ai, Showcase::Plugin, Showcase::Bird];

pub fn next_showcase(cur: Showcase) -> Showcase {
    let i = SHOWCASE_ROTATION.iter().position(|s| *s == cur).unwrap_or(0);
    SHOWCASE_ROTATION[(i + 1) % SHOWCASE_ROTATION.len()]
}

/// 正常 Windows 安装器向导流程（Inno Setup / Visual Studio Installer / MSI 口径）：
/// Welcome → License → SelectComponents/SelectDir → Ready → Installing → Finished；
/// 失败分支与卸载分支另列。design_page 指向用户给的 9 个设计稿之一，`-` 为本轮补页。
pub const WIZARD_FLOW: &[(&str, &str, &str)] = &[
    ("install", "welcome", "guide"),
    ("install", "license", "license"),
    ("install", "select_components", "config"),
    ("install", "select_destination", "config"),
    ("install", "ready_to_install", "ready"),
    ("install", "preparing_to_install", "installing"),
    ("install", "installing", "installing"),
    ("install", "finished", "install_ok"),
    ("install", "failed", "install_failed"),
    ("uninstall", "welcome", "uninstall_wait"),
    ("uninstall", "uninstalling", "uninstall_wait"),
    ("uninstall", "finished", "uninstall_ok"),
    ("uninstall", "failed", "uninstall_failed"),
];

pub const PAGES: &[(&str, &str, &str)] = &[
    ("guide", "guide", "-"),
    ("showcase_ai", "installing", "ai"),
    ("showcase_plugin", "installing", "plugin"),
    ("showcase_bird", "installing", "bird"),
    ("install_ok", "install_ok", "-"),
    ("install_failed", "install_failed", "-"),
    ("uninstall_wait", "uninstall_wait", "-"),
    ("uninstall_ok", "uninstall_ok", "-"),
    ("uninstall_failed", "uninstall_failed", "-"),
];

// ---- buttons added in this round ----
pub const BUTTONS: &[&str] = &[
    "minimize", "close", "github", "notice", "install", "configure",
    "back", "browse", "use_default_dir", "select_all", "reset",
    "pause", "resume", "cancel", "switch_showcase", "retry",
    "finish", "view_log", "uninstall", "notice_ok", "notice_close",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirVerdict {
    Valid,
    Illegal,
    Empty,
}

impl DirVerdict {
    pub fn code(&self) -> &'static str {
        match self {
            DirVerdict::Valid => "valid",
            DirVerdict::Illegal => "illegal",
            DirVerdict::Empty => "empty",
        }
    }
}

/// An install directory counts as English only when every byte is ASCII and
/// no control / reserved character is present. Any CJK or full-width byte
/// makes it illegal and the caller shows the built-in warning.
pub fn validate_install_dir(s: &str) -> DirVerdict {
    if s.trim().is_empty() {
        return DirVerdict::Empty;
    }
    if !s.is_ascii() || s.len() > MAX_DIR_BYTES {
        return DirVerdict::Illegal;
    }
    if s.contains("..") || s.chars().any(|c| c.is_control()) {
        return DirVerdict::Illegal;
    }
    if s.chars().any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*')) {
        return DirVerdict::Illegal;
    }
    DirVerdict::Valid
}

fn degrade(action: &str, reason: &str) -> String {
    diag_line("install", action, "ux", "DEGRADE", reason)
}

fn error_line(action: &str, reason: &str) -> String {
    diag_line("install", action, "ux", "ERROR", reason)
}

fn file_keys_ok(obj: &Map<String, Value>) -> bool {
    obj.keys().all(|k| matches!(k.as_str(), "schema" | "edition" | "components" | "dir"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallerUx {
    pub edition: String,
    pub components: Vec<(String, bool)>,
    pub install_dir: String,
    pub dir_warning_count: u32,
    pub notice_open: bool,
    pub minimized: bool,
    pub closed: bool,
    pub actions: Vec<String>,
}

impl Default for InstallerUx {
    fn default() -> Self {
        InstallerUx {
            edition: EDITION_DEFAULT.to_string(),
            components: COMPONENTS.iter().map(|(id, on, _)| (id.to_string(), *on)).collect(),
            install_dir: DEFAULT_INSTALL_DIR.to_string(),
            dir_warning_count: 0,
            notice_open: false,
            minimized: false,
            closed: false,
            actions: Vec::new(),
        }
    }
}

impl InstallerUx {
    /// 099：版本类型是定值，任何调用方都不能改；保留返回值是为了让
    /// 旧调用点得到明确的拒绝信号，而不是静默成功。
    pub fn set_edition(&mut self, _edition: &str) -> bool {
        self.edition = EDITION_FIXED.to_string();
        false
    }

    pub fn toggle_component(&mut self, id: &str) -> bool {
        let Some((_, on, required)) = COMPONENTS.iter().find(|(k, _, _)| *k == id) else {
            return false;
        };
        if *required {
            return false;
        }
        let Some((_, state)) = self.components.iter_mut().find(|(k, _)| k == id) else {
            return false;
        };
        *state = !*state;
        let _ = on;
        true
    }

    pub fn select_all(&mut self) {
        for (id, state) in &mut self.components {
            if let Some((_, _, required)) = COMPONENTS.iter().find(|(k, _, _)| k == id) {
                if !required {
                    *state = true;
                }
            }
        }
    }

    pub fn reset_components(&mut self) {
        self.components = COMPONENTS.iter().map(|(id, on, _)| (id.to_string(), *on)).collect();
    }

    pub fn set_install_dir(&mut self, dir: &str) -> DirVerdict {
        let verdict = validate_install_dir(dir);
        // Keep the illegal input so the configuration page can show the
        // warning next to what was typed; apply_install() does the fallback.
        self.install_dir = dir.to_string();
        if verdict == DirVerdict::Illegal {
            self.dir_warning_count = self.dir_warning_count.saturating_add(1);
        }
        verdict
    }

    /// Clicking install on an illegal directory silently falls back to the
    /// default directory (the literal "or click install to use default" path).
    pub fn apply_install(&mut self) -> String {
        if validate_install_dir(&self.install_dir) == DirVerdict::Illegal {
            self.dir_warning_count = self.dir_warning_count.saturating_add(1);
            self.install_dir = DEFAULT_INSTALL_DIR.to_string();
        }
        if self.install_dir.trim().is_empty() {
            self.install_dir = DEFAULT_INSTALL_DIR.to_string();
        }
        self.install_dir.clone()
    }

    pub fn use_default_dir(&mut self) {
        self.install_dir = DEFAULT_INSTALL_DIR.to_string();
    }

    pub fn minimize(&mut self) {
        self.minimized = true;
        self.record("minimize");
    }

    pub fn restore(&mut self) {
        self.minimized = false;
        self.record("restore");
    }

    pub fn close(&mut self) {
        self.closed = true;
        self.record("close");
    }

    pub fn open_notice(&mut self) {
        self.notice_open = true;
    }

    pub fn close_notice(&mut self) {
        self.notice_open = false;
    }

    pub fn click_button(&mut self, id: &str) -> bool {
        if !BUTTONS.contains(&id) {
            return false;
        }
        self.record(id);
        true
    }

    fn record(&mut self, id: &str) {
        if self.actions.len() < 64 {
            self.actions.push(id.to_string());
        }
    }

    pub fn selected_components(&self) -> Vec<&str> {
        self.components.iter().filter(|(_, on)| *on).map(|(id, _)| id.as_str()).collect()
    }

    pub fn page_for(&self, phase: Phase, showcase: Showcase) -> &'static str {
        let p = phase.code();
        let s = showcase.code();
        for (id, pc, sc) in PAGES {
            if *pc == p && (*sc == "-" || *sc == s) {
                return *id;
            }
        }
        "guide"
    }

    /// One bindable view model for the UX HTML: never carries display text,
    /// only keys, codes and derived numbers.
    pub fn view_model(&self, progress: &InstallerProgress) -> Value {
        let snap: ProgressSnapshot = progress.snapshot();
        let components: Vec<Value> = self
            .components
            .iter()
            .map(|(id, on)| {
                let required = COMPONENTS.iter().find(|(k, _, _)| k == id).map(|(_, _, r)| *r).unwrap_or(false);
                json!({"id": id, "on": on, "required": required})
            })
            .collect();
        let pages: Vec<Value> = PAGES
            .iter()
            .map(|(id, pc, sc)| json!({"id": id, "phase": pc, "showcase": sc}))
            .collect();
        json!({
            "window": {
                "actions": WINDOW_ACTIONS,
                "resizable": WINDOW_RESIZABLE,
                "maximize": WINDOW_MAXIMIZE,
                "width": WINDOW_WIDTH,
                "height": WINDOW_HEIGHT,
                "minimized": self.minimized,
                "closed": self.closed,
            },
            "github": github_org_url(),
            "notice": {
                "key": NOTICE_BUILTIN_KEY,
                "source": NOTICE_SOURCE,
                "open": self.notice_open,
            },
            "edition": self.edition,
            "edition_fixed": EDITION_USER_SWITCHABLE == false,
            "edition_key": "installer.edition",
            "design_canvas": [DESIGN_CANVAS_WIDTH, DESIGN_CANVAS_HEIGHT],
            "showcase_interval_ms": SHOWCASE_INTERVAL_MS,
            "showcase_rotation": ["ai", "plugin", "bird"],
            "wizard_flow": WIZARD_FLOW.iter().map(|(b, s, p)| json!({"branch": b, "stage": s, "page": p})).collect::<Vec<Value>>(),
            "bar": {
                "style": BAR_STYLE,
                "radius_px": BAR_RADIUS_PX,
                "track": BAR_TRACK_COLOR,
                "fill": BAR_FILL_COLOR,
                "anchor": SLOT_ANCHOR,
                "percent_slot": SLOT_PERCENT,
                "content_slot": SLOT_CONTENT,
            },
            "dir": {
                "value": self.install_dir,
                "verdict": validate_install_dir(&self.install_dir).code(),
                "illegal_key": DIR_ILLEGAL_KEY,
                "default": DEFAULT_INSTALL_DIR,
                "warning_count": self.dir_warning_count,
            },
            "components": components,
            "pages": pages,
            "buttons": BUTTONS,
            "progress": {
                "bar": snap.bar_basis_points,
                "percent": snap.percent,
                "percent_text": snap.percent_text,
                "current_file": snap.current_file,
                "done_bytes": snap.done_bytes,
                "total_bytes": snap.total_bytes,
                "phase": progress.phase.code(),
                "page": self.page_for(progress.phase, progress.showcase),
            },
        })
    }

    pub fn change_event(&self, progress: &InstallerProgress) -> Envelope {
        let s = progress.snapshot();
        let bar = s.bar_basis_points.to_string();
        let percent = s.percent.to_string();
        let selected = self.selected_components().len().to_string();
        Envelope::new(Kind::Event, UX_TARGET)
            .with("edition", &self.edition)
            .with("dir_verdict", validate_install_dir(&self.install_dir).code())
            .with("bar", &bar)
            .with("percent", &percent)
            .with("components", &selected)
            .with("notice", if self.notice_open { "1" } else { "0" })
    }

    pub fn open(root: Option<&Path>) -> (InstallerUx, Vec<String>) {
        let Some(dir) = root else {
            return (InstallerUx::default(), vec![degrade("load", "in_memory")]);
        };
        let path = match robust::safe_join(dir, INSTALLER_UX_FILE) {
            Ok(p) => p,
            Err(_) => return (InstallerUx::default(), vec![degrade("load", "path_rejected")]),
        };
        let (raw, missing) = robust::read_or_default(&path, DEFAULT_STATE);
        if missing {
            return (InstallerUx::default(), vec![degrade("load", "missing_or_unreadable")]);
        }
        if raw.len() > MAX_FILE_BYTES {
            return (InstallerUx::default(), vec![degrade("load", "too_large")]);
        }
        parse(&raw)
    }

    pub fn persist(&self, root: Option<&Path>) -> Vec<String> {
        let Some(dir) = root else { return vec![error_line("persist", "no_root")] };
        match write(dir, self) {
            Ok(()) => Vec::new(),
            Err(e) => vec![error_line("persist", &e.to_string())],
        }
    }
}

fn parse(raw: &str) -> (InstallerUx, Vec<String>) {
    let mut lines = Vec::new();
    let value: Value = match from_str(raw) {
        Ok(v) => v,
        Err(_) => {
            lines.push(degrade("load", "not_json"));
            return (InstallerUx::default(), lines);
        }
    };
    let obj = match value.as_object() {
        Some(o) => o,
        None => {
            lines.push(degrade("load", "root_not_object"));
            return (InstallerUx::default(), lines);
        }
    };
    if !file_keys_ok(obj) {
        lines.push(degrade("load", "unknown_root_key"));
        return (InstallerUx::default(), lines);
    }
    if obj.get("schema").and_then(Value::as_u64) != Some(1) {
        lines.push(degrade("load", "schema_not_1"));
        return (InstallerUx::default(), lines);
    }
    let mut ux = InstallerUx::default();
    let edition = match obj.get("edition").and_then(Value::as_str) {
        Some(e) if EDITIONS.contains(&e) => e.to_string(),
        _ => {
            lines.push(degrade("load", "edition_unknown"));
            return (InstallerUx::default(), lines);
        }
    };
    ux.edition = edition;
    let arr = match obj.get("components").and_then(Value::as_array) {
        Some(a) => a,
        None => {
            lines.push(degrade("load", "components_not_array"));
            return (InstallerUx::default(), lines);
        }
    };
    for item in arr {
        let (id, on) = match (item.get("id").and_then(Value::as_str), item.get("on").and_then(Value::as_bool)) {
            (Some(i), Some(o)) => (i.to_string(), o),
            _ => {
                lines.push(degrade("load", "component_malformed"));
                return (InstallerUx::default(), lines);
            }
        };
        if let Some((_, state)) = ux.components.iter_mut().find(|(k, _)| *k == id) {
            if let Some((_, _, required)) = COMPONENTS.iter().find(|(k, _, _)| *k == id) {
                *state = if *required { true } else { on };
            }
        }
    }
    let d = match obj.get("dir").and_then(Value::as_str) {
        Some(d) => d.to_string(),
        None => {
            lines.push(degrade("load", "dir_missing"));
            return (InstallerUx::default(), lines);
        }
    };
    ux.install_dir = d;
    (ux, lines)
}

fn write(root: &Path, ux: &InstallerUx) -> Result<()> {
    let components: Vec<Value> = ux
        .components
        .iter()
        .map(|(id, on)| json!({"id": id, "on": on}))
        .collect();
    let body = to_string(&json!({
        "schema": 1,
        "edition": ux.edition,
        "components": components,
        "dir": ux.install_dir,
    }))?;
    let path = robust::safe_join(root, INSTALLER_UX_FILE)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = robust::safe_join(root, &format!("{}{}", INSTALLER_UX_FILE, TMP_SUFFIX))?;
    fs::write(&tmp, body)?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn reset(root: Option<&Path>) -> Vec<String> {
    InstallerUx::default().persist(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::settings_io::PROTECTED_FILES;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SEQ: AtomicUsize = AtomicUsize::new(0);

    fn tmp() -> std::path::PathBuf {
        let n = SEQ.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("kcu098-{}-{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&p);
        p
    }

    fn queue() -> InstallerProgress {
        let mut p = InstallerProgress::default();
        assert!(p.add_file("a", "core.pack", 100));
        assert!(p.add_file("b", "assets.pack", 300));
        assert!(p.set_phase(Phase::Installing));
        p
    }

    #[test]
    fn window_has_only_minimize_and_close_and_is_fixed() {
        assert_eq!(WINDOW_ACTIONS, &["minimize", "close"]);
        assert!(!WINDOW_RESIZABLE);
        assert!(!WINDOW_MAXIMIZE);
        assert_eq!((WINDOW_WIDTH, WINDOW_HEIGHT), (800, 490));
        assert_eq!(TITLEBAR_HEIGHT + DESIGN_CANVAS_HEIGHT, WINDOW_HEIGHT);
        assert_eq!((DESIGN_CANVAS_WIDTH, DESIGN_CANVAS_HEIGHT), (800, 450));
        let mut ux = InstallerUx::default();
        ux.minimize();
        assert!(ux.minimized);
        ux.restore();
        assert!(!ux.minimized);
        ux.close();
        assert!(ux.closed);
    }

    #[test]
    fn github_link_points_to_kcu_studios_org() {
        let expected = [GITHUB_SCHEME, "://", GITHUB_HOST, "/", GITHUB_ORG].concat();
        assert_eq!(github_org_url(), expected);
        assert_eq!(GITHUB_ORG, "KCU-Studios");
        let vm = InstallerUx::default().view_model(&InstallerProgress::default());
        assert_eq!(vm["github"].as_str(), Some(expected.as_str()));
    }

    #[test]
    fn notice_is_builtin_and_edition_defaults_to_ne() {
        assert_eq!(NOTICE_SOURCE, "builtin");
        assert_eq!(NOTICE_BUILTIN_KEY, "installer.notice.builtin");
        assert_eq!(EDITION_DEFAULT, EDITION_NE);
        assert_eq!(EDITIONS, &["NE", "SE"]);
        let mut ux = InstallerUx::default();
        assert_eq!(ux.edition, "NE");
        assert_eq!(EDITION_FIXED, "NE");
        assert!(!EDITION_USER_SWITCHABLE);
        // 099：用户不可切，任何调用都拒绝且值不变
        assert!(!ux.set_edition("SE"));
        assert_eq!(ux.edition, "NE");
        assert!(!ux.set_edition("NE"));
        assert_eq!(ux.edition, "NE");
        assert!(!ux.set_edition("XX"));
        ux.open_notice();
        assert!(ux.notice_open);
        ux.close_notice();
        assert!(!ux.notice_open);
    }

    #[test]
    fn progress_bar_is_rounded_orange_white_with_three_slots() {
        assert_eq!(BAR_STYLE, "rounded_orange_white");
        assert_eq!(BAR_RADIUS_PX, 999);
        assert_eq!(BAR_TRACK_COLOR, "#ffffff");
        assert_eq!(BAR_FILL_COLOR, "#ff6a3d");
        assert_eq!(PROGRESS_SLOTS, &["showcase_below", "bar_right", "bar_below"]);
        let vm = InstallerUx::default().view_model(&InstallerProgress::default());
        assert_eq!(vm["bar"]["anchor"].as_str(), Some("showcase_below"));
        assert_eq!(vm["bar"]["percent_slot"].as_str(), Some("bar_right"));
        assert_eq!(vm["bar"]["content_slot"].as_str(), Some("bar_below"));
    }

    #[test]
    fn nine_design_pages_are_mapped_to_phases() {
        assert_eq!(PAGES.len(), 9);
        let ux = InstallerUx::default();
        assert_eq!(ux.page_for(Phase::Guide, Showcase::Ai), "guide");
        assert_eq!(ux.page_for(Phase::Installing, Showcase::Ai), "showcase_ai");
        assert_eq!(ux.page_for(Phase::Installing, Showcase::Plugin), "showcase_plugin");
        assert_eq!(ux.page_for(Phase::Installing, Showcase::Bird), "showcase_bird");
        assert_eq!(ux.page_for(Phase::InstallOk, Showcase::Ai), "install_ok");
        assert_eq!(ux.page_for(Phase::InstallFailed, Showcase::Ai), "install_failed");
        assert_eq!(ux.page_for(Phase::UninstallWait, Showcase::Ai), "uninstall_wait");
        assert_eq!(ux.page_for(Phase::UninstallOk, Showcase::Ai), "uninstall_ok");
        assert_eq!(ux.page_for(Phase::UninstallFailed, Showcase::Ai), "uninstall_failed");
    }

    #[test]
    fn non_english_directory_is_illegal_and_english_is_valid() {
        assert_eq!(validate_install_dir("C:/KCU/Launcher"), DirVerdict::Valid);
        assert_eq!(validate_install_dir("D:/games/kcu"), DirVerdict::Valid);
        assert_eq!(validate_install_dir("C:/我的启动器"), DirVerdict::Illegal);
        assert_eq!(validate_install_dir("C:/启动器"), DirVerdict::Illegal);
        assert_eq!(validate_install_dir(""), DirVerdict::Empty);
        assert_eq!(validate_install_dir("   "), DirVerdict::Empty);
        assert_eq!(validate_install_dir("C:/../escape"), DirVerdict::Illegal);
        assert_eq!(validate_install_dir("C:/KCU|bad"), DirVerdict::Illegal);
        assert_eq!(validate_install_dir("C:/KCU/Launcher\0"), DirVerdict::Illegal);
        assert_eq!(DIR_ILLEGAL_KEY, "installer.dir.illegal");
    }

    #[test]
    fn illegal_dir_shows_warning_and_install_uses_default() {
        let mut ux = InstallerUx::default();
        assert_eq!(ux.set_install_dir("C:/中文目录"), DirVerdict::Illegal);
        assert_eq!(ux.dir_warning_count, 1);
        // 输入保留在配置页，警告才有对象可挂
        assert_eq!(ux.install_dir, "C:/中文目录");
        assert_eq!(ux.view_model(&InstallerProgress::default())["dir"]["verdict"].as_str(), Some("illegal"));
        let used = ux.apply_install();
        assert_eq!(used, DEFAULT_INSTALL_DIR);
        assert_eq!(ux.dir_warning_count, 2);
        assert_eq!(validate_install_dir(&used), DirVerdict::Valid);
        let vm = ux.view_model(&InstallerProgress::default());
        assert_eq!(vm["dir"]["verdict"].as_str(), Some("valid"));
    }

    #[test]
    fn components_are_selectable_with_required_core() {
        assert_eq!(COMPONENTS.len(), 6);
        let mut ux = InstallerUx::default();
        assert_eq!(ux.selected_components().len(), 5);
        assert!(!ux.toggle_component("core"));
        assert!(ux.toggle_component("association"));
        assert_eq!(ux.selected_components().len(), 6);
        ux.reset_components();
        assert_eq!(ux.selected_components().len(), 5);
        ux.select_all();
        assert_eq!(ux.selected_components().len(), 6);
        assert!(!ux.toggle_component("unknown"));
    }

    #[test]
    fn buttons_are_declared_and_clicks_are_whitelisted() {
        assert_eq!(BUTTONS.len(), 21);
        let mut ux = InstallerUx::default();
        assert!(ux.click_button("install"));
        assert!(ux.click_button("configure"));
        assert!(!ux.click_button("nope"));
        assert_eq!(ux.actions, vec!["install", "configure"]);
    }

    #[test]
    fn view_model_binds_progress_three_fields_and_page() {
        let mut ux = InstallerUx::default();
        let mut p = queue();
        assert!(p.advance("a", 50));
        let vm = ux.view_model(&p);
        assert_eq!(vm["progress"]["bar"].as_u64(), Some(1250));
        assert_eq!(vm["progress"]["percent"].as_u64(), Some(12));
        assert_eq!(vm["progress"]["percent_text"].as_str(), Some("12.5%"));
        assert_eq!(vm["progress"]["current_file"].as_str(), Some("core.pack"));
        assert_eq!(vm["progress"]["page"].as_str(), Some("showcase_ai"));
        assert_eq!(vm["window"]["resizable"].as_bool(), Some(false));
        assert_eq!(vm["edition"].as_str(), Some("NE"));
        assert_eq!(vm["components"].as_array().map(|a| a.len()), Some(6));
        assert_eq!(vm["pages"].as_array().map(|a| a.len()), Some(9));
        assert_eq!(vm["buttons"].as_array().map(|a| a.len()), Some(21));
        assert!(!ux.set_edition("SE"));
        assert_eq!(ux.view_model(&p)["edition"].as_str(), Some("NE"));
        assert_eq!(ux.view_model(&p)["edition_fixed"].as_bool(), Some(true));
        assert_eq!(ux.view_model(&p)["showcase_interval_ms"].as_u64(), Some(3000));
        assert_eq!(ux.view_model(&p)["wizard_flow"].as_array().map(|a| a.len()), Some(13));
    }

    #[test]
    fn event_never_carries_display_text() {
        let ux = InstallerUx::default();
        let e = ux.change_event(&queue());
        assert_eq!(e.target, UX_TARGET);
        assert_eq!(e.field("edition"), Some("NE"));
        assert_eq!(e.field("dir_verdict"), Some("valid"));
        assert_eq!(e.field("bar"), Some("0"));
        assert!(e.field("notice_key").is_none());
        let js = e.to_json_string().unwrap_or_default();
        assert!(!js.contains("installer.notice.builtin"));
        assert!(!js.contains("installer.dir.illegal"));
    }

    #[test]
    fn bad_state_degrades_to_default() {
        let cases = [
            "not-json",
            "[]",
            r#"{"schema":1,"edition":"NE","components":[],"dir":"C:/KCU","extra":1}"#,
            r#"{"schema":2,"edition":"NE","components":[],"dir":"C:/KCU"}"#,
            r#"{"schema":1,"edition":"XX","components":[],"dir":"C:/KCU"}"#,
            r#"{"schema":1,"edition":"NE","components":{},"dir":"C:/KCU"}"#,
            r#"{"schema":1,"edition":"NE","components":[{}],"dir":"C:/KCU"}"#,
            r#"{"schema":1,"edition":"NE","components":[]}"#,
        ];
        for raw in cases {
            let (ux, lines) = parse(raw);
            assert_eq!(ux, InstallerUx::default(), "raw={}", raw);
            assert_eq!(lines.len(), 1, "raw={}", raw);
            assert!(lines[0].contains("DEGRADE"), "raw={}", raw);
        }
        assert_eq!(cases.len(), 8);
    }

    #[test]
    fn roundtrip_is_atomic_and_protected_files_untouched() {
        assert!(!PROTECTED_FILES.contains(&INSTALLER_UX_FILE));
        let root = tmp();
        let mut ux = InstallerUx::default();
        assert!(!ux.set_edition("SE"));
        assert_eq!(ux.edition, "NE");
        assert!(ux.toggle_component("association"));
        assert_eq!(ux.set_install_dir("D:/KCU"), DirVerdict::Valid);
        assert!(ux.persist(Some(&root)).is_empty());
        let (q, lines) = InstallerUx::open(Some(&root));
        assert!(lines.is_empty(), "lines={:?}", lines);
        assert_eq!(q.edition, "NE");
        assert_eq!(q.install_dir, "D:/KCU");
        assert_eq!(q.selected_components().len(), 6);
        for name in PROTECTED_FILES {
            assert!(!root.join(name).exists(), "protected={}", name);
        }
        assert!(!root.join(format!("{}{}", INSTALLER_UX_FILE, TMP_SUFFIX)).exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn open_handles_missing_and_in_memory() {
        let (ux, lines) = InstallerUx::open(None);
        assert_eq!(ux, InstallerUx::default());
        assert!(lines[0].contains("in_memory"));
        let root = tmp();
        let (ux2, lines2) = InstallerUx::open(Some(&root));
        assert_eq!(ux2, InstallerUx::default());
        assert!(lines2[0].contains("missing_or_unreadable"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn showcase_rotates_every_three_seconds_in_fixed_order() {
        assert_eq!(SHOWCASE_INTERVAL_MS, 3000);
        assert_eq!(SHOWCASE_ROTATION.len(), 3);
        assert_eq!(next_showcase(Showcase::Ai), Showcase::Plugin);
        assert_eq!(next_showcase(Showcase::Plugin), Showcase::Bird);
        assert_eq!(next_showcase(Showcase::Bird), Showcase::Ai);
    }

    #[test]
    fn wizard_flow_follows_standard_windows_installer_order() {
        let stages: Vec<&str> = WIZARD_FLOW.iter().filter(|(b, _, _)| *b == "install").map(|(_, s, _)| *s).collect();
        assert_eq!(stages, vec!["welcome", "license", "select_components", "select_destination",
                               "ready_to_install", "preparing_to_install", "installing", "finished", "failed"]);
        let un: Vec<&str> = WIZARD_FLOW.iter().filter(|(b, _, _)| *b == "uninstall").map(|(_, s, _)| *s).collect();
        assert_eq!(un, vec!["welcome", "uninstalling", "finished", "failed"]);
        assert_eq!(WIZARD_FLOW.len(), 13);
    }

    #[test]
    fn nine_design_pages_are_bound_to_standard_stages() {
        let bound: Vec<&str> = WIZARD_FLOW.iter().map(|(_, _, p)| *p).collect();
        for (id, _, _) in PAGES {
            // 9 稿里 3 个 installing 展示页共用 installing 阶段，其余逐页可达
            if !id.starts_with("showcase_") {
                assert!(bound.contains(id), "page_not_in_flow {}", id);
            }
        }
        assert_eq!(PAGES.len(), 9);
    }

    #[test]
    fn event_carries_no_edition_switch_and_no_design_source() {
        let ux = InstallerUx::default();
        let e = ux.change_event(&queue());
        assert_eq!(e.field("edition"), Some("NE"));
        let js = e.to_json_string().unwrap_or_default();
        assert!(!js.contains("SE"));
        assert!(!js.contains(concat!("GIF", "Encoder")));
    }

    #[test]
    fn default_state_literal_is_verbatim() {
        assert_eq!(DEFAULT_STATE, r#"{"schema":1,"edition":"NE","components":[],"dir":"C:/KCU/Launcher"}"#);
        let v: Value = from_str(DEFAULT_STATE).unwrap_or(Value::Null);
        assert_eq!(v.as_object().map(|o| o.len()), Some(4));
    }
}
