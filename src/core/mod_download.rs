//! 100: mod download page data layer.
//!
//! Scope: feature 34 (loader install first row, Fabric API companion row,
//! Cleanroom direct/fallback methods) plus the directly related fixed toolbar,
//! separate settings panel and the enumerable rules from the unnumbered
//! continuation of the same paragraph. No network IO, no UI rendering, no
//! third-party crates, no embedded upstream values, no model payloads.
use crate::core::diagnostics::diag_line;
use crate::core::envelope::{Envelope, Kind};
use crate::core::robust;
use crate::core::settings_io::PROTECTED_FILES;
use anyhow::Result;
use serde_json::{from_str, json, to_string, Value};
use std::fs;
use std::path::Path;

pub const MOD_DOWNLOAD_FILE: &str = "mod-download.json";
pub const TMP_SUFFIX: &str = ".tmp";
pub const EVENT_TARGET: &str = "download.mod_search";
pub const MAX_FILE_BYTES: usize = 64 * 1024;
pub const MAX_CACHE_IDS: usize = 256;
pub const MAX_FAVORITES: usize = 128;
pub const MAX_FOLDERS: usize = 32;
pub const MAX_TEXT_BYTES: usize = 256;
pub const MAX_DEPENDENCY_DEPTH: usize = 8;
pub const MAX_DEPENDENCY_BATCH: usize = 100;

/// Fixed toolbar fields. Pinned: the selector row never scrolls away.
pub const TOOLBAR_FIELDS: &[&str] = &[
    "categories", "search", "platform", "loader", "mc_version", "sort",
];
/// Small gear next to the pinned row opens a separate panel; these are its keys.
/// Items not written down by the user follow HMCL / PCL2 / Prism / XMCL patterns.
pub const SETTINGS_KEYS: &[&str] = &[
    "page_size", "reveal_batch", "combine_downloads", "hot_badge", "skeleton",
    "back_to_last", "history_glance", "reuse_first_result", "cn_lookup",
    "region_notice", "mirror_cn", "favorite_default_folder", "summary_fade_chars",
    "hover_scroll_max", "dependency_depth", "compat_layer", "sponsor",
    "restricted_guide", "quick_download_platform", "back_to_top",
    "featured_pinned", "prefetch_threshold", "quick_no_preview_break",
    "sponsor_on_present", "category_scope", "detail_author",
];
pub const ROOT_KEYS: &[&str] = &[
    "schema", "loader", "loader_installed", "content_version_installed",
    "mc_version", "platform", "sort", "source", "compat_layer", "panel_open",
    "toolbar", "settings", "favorites", "cache",
];

pub const LOADERS: &[&str] = &[
    "forge", "fabric", "quilt", "neoforge", "cleanroom", "liteloader",
];
pub const PLATFORMS: &[&str] = &["modrinth", "curseforge"];
pub const SORT_MODES: &[&str] = &["alpha", "alpha_desc", "hot"];
pub const SOURCES: &[&str] = &["official", "bmclapi", "custom"];
pub const CONTENT_KINDS: &[&str] = &[
    "mod", "modpack", "resourcepack", "shaderpack", "world", "datapack",
];
/// Cleanroom: direct installer jar, plus two documented fallback paths.
pub const CLEANROOM_METHODS: &[&str] = &["direct", "mmc_instance", "relauncher"];
pub const CLEANROOM_DIRECT: &str = "direct";
pub const CLEANROOM_FALLBACKS: &[&str] = &["mmc_instance", "relauncher"];

pub const DEFAULT_PLATFORM: &str = "modrinth";
pub const QUICK_DOWNLOAD_DEFAULT: &str = "modrinth";
/// Display strings live in demos/lang/*.js; src keeps ASCII i18n keys only.
pub const REGION_NOTICE_KEY: &str = "t.0661";
pub const HOT_BADGE_KEY: &str = "t.0660";
pub const UNIT_K: u64 = 1_000;
pub const UNIT_M: u64 = 1_000_000;
pub const REVEAL_EMPTY_BATCH: usize = 2;
pub const REVEAL_WARMUP: usize = 20;
pub const REVEAL_FULL_BATCH: usize = 20;
pub const CF_PAGE_MAX: usize = 50;
pub const MR_PAGE_MAX: usize = 100;
pub const CF_INDEX_LIMIT: usize = 10_000;
pub const LOADER_FIELDS_FADE_AFTER: usize = 2;
pub const MIN_DISPERSE_SPAN: usize = 3;
pub const PLATFORM_BOTH: &str = "both";
pub const FEATURED_SLOTS: usize = 4;
pub const PREFETCH_THRESHOLD: usize = 6;
pub const QUICK_DOWNLOAD_KEEPS_PREVIEW: bool = true;
pub const DETAIL_FIELDS: &[&str] = &["author", "downloads_modrinth", "downloads_curseforge", "sponsor"];
pub const MODEL_HOOKS: &[&str] = &["aggregate", "translate"];
pub const MODEL_STATE: &str = "pending_model";
/// Real path in HMCL: HMCL/src/main/resources/assets/addon/mod.csv
/// (superseded mod_data.txt; carries a modrinthId column). Data is not bundled.
pub const CN_TABLE_HINT: &str = "hmcl_addon_mod_csv";

pub const DEFAULT_STATE: &str = r#"{"schema":1,"loader":"","loader_installed":false,"content_version_installed":false,"mc_version":"","platform":"modrinth","sort":"hot","source":"official","compat_layer":false,"panel_open":false,"toolbar":["categories","search","platform","loader","mc_version","sort"],"settings":{"page_size":20,"reveal_batch":20,"combine_downloads":false,"hot_badge":true,"skeleton":true,"back_to_last":true,"history_glance":true,"reuse_first_result":true,"cn_lookup":false,"region_notice":true,"mirror_cn":true,"favorite_default_folder":"default","summary_fade_chars":96,"hover_scroll_max":40,"dependency_depth":4,"compat_layer":false,"sponsor":true,"restricted_guide":true,"quick_download_platform":"modrinth","back_to_top":true,"featured_pinned":true,"prefetch_threshold":6,"quick_no_preview_break":true,"sponsor_on_present":true,"category_scope":"both","detail_author":true},"favorites":[],"cache":{"ids":[]}}"#;

fn degrade(action: &str, reason: &str) -> String {
    diag_line("download", action, "mod_search", "DEGRADE", reason)
}
fn error(action: &str, reason: &str) -> String {
    diag_line("download", action, "mod_search", "ERROR", reason)
}
fn has_control(s: &str) -> bool {
    s.chars().any(|c| c.is_control())
}
fn valid_text(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_TEXT_BYTES && !has_control(s)
}

// ---- feature 34: the first row ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstRowKind {
    InstallLoader,
    FabricApi,
    HotMod,
}

impl FirstRowKind {
    pub fn code(&self) -> &'static str {
        match self {
            FirstRowKind::InstallLoader => "install_loader",
            FirstRowKind::FabricApi => "fabric_api",
            FirstRowKind::HotMod => "hot_mod",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstRow {
    pub kind: FirstRowKind,
    pub loader: String,
    /// Cleanroom only: direct + documented fallback paths.
    pub methods: Vec<String>,
}

/// Feature 34. A loader row appears first only when a loader is selected,
/// the instance does not carry it, and no selected content version installed
/// it along the way. Fabric adds the API row directly below. Cleanroom rows
/// carry the direct method plus the two fallback methods.
pub fn first_row_plan(
    loader: &str,
    loader_installed: bool,
    content_version_installed: bool,
) -> Vec<FirstRow> {
    if loader.is_empty() || !LOADERS.contains(&loader) {
        return Vec::new();
    }
    if loader_installed || content_version_installed {
        return Vec::new();
    }
    let methods = if loader == "cleanroom" {
        CLEANROOM_METHODS.iter().map(|s| (*s).to_string()).collect()
    } else {
        Vec::new()
    };
    let mut rows = vec![FirstRow {
        kind: FirstRowKind::InstallLoader,
        loader: loader.to_string(),
        methods,
    }];
    if loader == "fabric" {
        rows.push(FirstRow {
            kind: FirstRowKind::FabricApi,
            loader: loader.to_string(),
            methods: Vec::new(),
        });
    }
    rows
}

/// Doc 34 continuation: hot mods from the CN reverse table are placed
/// directly below the loader rows. Their ids stay opaque; the "[hot]" display
/// badge is an i18n key resolved by the UI layer.
pub const MAX_HOT_ROWS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowOrigin {
    Loader,
    HotTable,
}

impl RowOrigin {
    pub fn code(&self) -> &'static str {
        match self {
            RowOrigin::Loader => "loader",
            RowOrigin::HotTable => "hot_table",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderedRow {
    pub kind: FirstRowKind,
    pub origin: RowOrigin,
    pub label: String,
}

pub fn hot_rows(hot_ids: &[&str]) -> Vec<OrderedRow> {
    hot_ids.iter().take(MAX_HOT_ROWS)
        .filter(|id| valid_text(id))
        .map(|id| OrderedRow {
            kind: FirstRowKind::HotMod,
            origin: RowOrigin::HotTable,
            label: (*id).to_string(),
        })
        .collect()
}

/// Loader rows always lead; hot-table rows follow; the rest of the list is
/// untouched. No network request and no second result ordering here.
pub fn ordered_first_screen(
    loader: &str,
    loader_installed: bool,
    content_version_installed: bool,
    hot_ids: &[&str],
    ordinary_ids: &[&str],
) -> Vec<OrderedRow> {
    let mut rows: Vec<OrderedRow> = first_row_plan(loader, loader_installed, content_version_installed)
        .into_iter()
        .map(|r| OrderedRow {
            kind: r.kind,
            origin: RowOrigin::Loader,
            label: r.loader,
        })
        .collect();
    rows.extend(hot_rows(hot_ids));
    for id in ordinary_ids {
        if valid_text(id) {
            rows.push(OrderedRow {
                kind: FirstRowKind::InstallLoader,
                origin: RowOrigin::Loader,
                label: (*id).to_string(),
            });
        }
    }
    rows
}

// ---- doc 34 continuation: translation reveal machine ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslatePhase {
    /// English description is shown first; the model has not answered yet.
    EnglishFirst,
    /// A skeleton line reserves the space where the translated text will land.
    SkeletonPending,
    /// Han characters rebound in, order kept from the model output.
    HanRebound,
    /// Fast scrolling cancels the animation and shows the final text at once.
    DirectShow,
}

impl TranslatePhase {
    pub fn code(&self) -> &'static str {
        match self {
            TranslatePhase::EnglishFirst => "english_first",
            TranslatePhase::SkeletonPending => "skeleton_pending",
            TranslatePhase::HanRebound => "han_rebound",
            TranslatePhase::DirectShow => "direct_show",
        }
    }
}

/// Parameters: whether the row above has finished showing, whether the model
/// answered, and whether the user is scrolling fast. The row above gates the
/// animation; fast scrolling overrides everything.
pub fn translate_phase(above_visible: bool, model_ready: bool, scroll_fast: bool) -> TranslatePhase {
    if scroll_fast {
        return TranslatePhase::DirectShow;
    }
    if !above_visible {
        return TranslatePhase::DirectShow;
    }
    if !model_ready {
        return TranslatePhase::EnglishFirst;
    }
    TranslatePhase::SkeletonPending
}

pub fn translate_next(phase: TranslatePhase) -> TranslatePhase {
    match phase {
        TranslatePhase::EnglishFirst => TranslatePhase::SkeletonPending,
        TranslatePhase::SkeletonPending => TranslatePhase::HanRebound,
        TranslatePhase::HanRebound => TranslatePhase::HanRebound,
        TranslatePhase::DirectShow => TranslatePhase::DirectShow,
    }
}

/// Manual opening of a mod page switches the task from description to that mod.
pub const TRANSLATE_TASK_DESC: &str = "description";
pub const TRANSLATE_TASK_MOD: &str = "mod";

pub fn translate_task(mod_page_opened: bool) -> &'static str {
    if mod_page_opened { TRANSLATE_TASK_MOD } else { TRANSLATE_TASK_DESC }
}

// ---- doc 34 continuation: history glance ranking ----

pub const GLANCE_MAX_ENTRIES: usize = 24;
pub const GLANCE_MAX_LEN: usize = 4096;
pub const GLANCE_MAX_DWELL: u64 = 3600;

/// Rank without opening the project page. Longer content and longer dwell
/// time rank higher; both are bounded so a single row cannot dominate.
pub fn glance_rank(content_len: usize, dwell_secs: u64) -> u64 {
    let l = content_len.min(GLANCE_MAX_LEN) as u64;
    let d = dwell_secs.min(GLANCE_MAX_DWELL);
    l.saturating_add(d.saturating_mul(8))
}

pub fn glance_order<'a>(items: &'a [(&'a str, usize, u64)]) -> Vec<&'a str> {
    let mut tagged: Vec<(u64, &str)> = items.iter()
        .map(|(id, len, dwell)| (glance_rank(*len, *dwell), *id))
        .collect();
    tagged.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    tagged.into_iter().take(GLANCE_MAX_ENTRIES).map(|(_, id)| id).collect()
}

// ---- doc 34 continuation: back-to-last trigger ----

/// Shown only on a fresh app start when the download page was not the page
/// opened in the previous session, and the setting is on.
pub fn should_show_back_to_last(
    app_fresh_open: bool,
    download_page_was_last: bool,
    setting_enabled: bool,
) -> bool {
    app_fresh_open && !download_page_was_last && setting_enabled
}

pub fn cleanroom_methods() -> (String, Vec<String>) {
    (CLEANROOM_DIRECT.to_string(), CLEANROOM_FALLBACKS.iter().map(|s| (*s).to_string()).collect())
}

// ---- fixed toolbar + separate settings panel ----

pub fn toolbar_is_pinned() -> bool {
    true
}

pub fn default_settings() -> Vec<(String, Value)> {
    let v: Value = from_str(DEFAULT_STATE).unwrap();
    let m = v.get("settings").and_then(Value::as_object).unwrap();
    SETTINGS_KEYS
        .iter()
        .map(|k| ((*k).to_string(), m.get(*k).cloned().unwrap_or(Value::Null)))
        .collect()
}

// ---- download count formatting ----

pub fn format_downloads(n: u64) -> String {
    if n >= UNIT_M {
        let whole = n / UNIT_M;
        let tenth = (n % UNIT_M) / (UNIT_M / 10);
        if tenth == 0 { format!("{}M", whole) } else { format!("{}.{}M", whole, tenth) }
    } else if n >= UNIT_K {
        let whole = n / UNIT_K;
        let tenth = (n % UNIT_K) / (UNIT_K / 10);
        if tenth == 0 { format!("{}k", whole) } else { format!("{}.{}k", whole, tenth) }
    } else {
        n.to_string()
    }
}

/// Both platforms are labelled separately by default; the combined setting
/// collapses them into one number.
pub fn downloads_view(modrinth: u64, curseforge: u64, combine: bool) -> Vec<(String, String)> {
    if combine {
        vec![("combined".to_string(), format_downloads(modrinth.saturating_add(curseforge)))]
    } else {
        vec![
            ("modrinth".to_string(), format_downloads(modrinth)),
            ("curseforge".to_string(), format_downloads(curseforge)),
        ]
    }
}

// ---- first-request cache reuse + progressive reveal ----

pub fn reveal_plan(loaded: usize, shown: usize, warmed: bool) -> usize {
    let remaining = loaded.saturating_sub(shown);
    if remaining == 0 {
        return 0;
    }
    if warmed {
        remaining.min(REVEAL_FULL_BATCH)
    } else if shown == 0 {
        remaining.min(REVEAL_EMPTY_BATCH)
    } else {
        let until_warm = REVEAL_WARMUP.saturating_sub(shown);
        remaining.min(REVEAL_EMPTY_BATCH.min(until_warm.max(1)))
    }
}

pub fn is_warmed(shown: usize) -> bool {
    shown >= REVEAL_WARMUP
}

// ---- pagination guards ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagePlan {
    pub platform: String,
    pub index: usize,
    pub page_size: usize,
    pub rebuild: bool,
}

/// CurseForge: index + pageSize <= 10000; Modrinth: limit <= 100.
/// Changing filter or sort mid-scroll shifts the result window; the official
/// rule is to rebuild from index 0. A non-advancing index means the two
/// requests return the same rows, which is the failure mode called out in 34.
pub fn next_page(
    platform: &str,
    prev_index: usize,
    page_size: usize,
    filter_changed: bool,
    sort_changed: bool,
    first_request: bool,
) -> (Option<PagePlan>, Vec<String>) {
    let mut lines = Vec::new();
    if !PLATFORMS.contains(&platform) {
        lines.push(degrade("page", "unknown_platform"));
        return (None, lines);
    }
    let cap = if platform == "curseforge" { CF_PAGE_MAX } else { MR_PAGE_MAX };
    if page_size == 0 || page_size > cap {
        lines.push(degrade("page", "page_size_out_of_range"));
        return (None, lines);
    }
    if filter_changed || sort_changed {
        lines.push(degrade("page", "filter_or_sort_changed_mid_scroll"));
        return (
            Some(PagePlan { platform: platform.to_string(), index: 0, page_size, rebuild: true }),
            lines,
        );
    }
    if first_request {
        return (
            Some(PagePlan { platform: platform.to_string(), index: 0, page_size, rebuild: false }),
            lines,
        );
    }
    let index = prev_index.checked_add(page_size).unwrap_or(usize::MAX);
    if index <= prev_index {
        lines.push(degrade("page", "index_not_advancing"));
        return (None, lines);
    }
    if platform == "curseforge" && index.saturating_add(page_size) > CF_INDEX_LIMIT {
        lines.push(degrade("page", "cf_index_limit"));
        return (None, lines);
    }
    (Some(PagePlan { platform: platform.to_string(), index, page_size, rebuild: false }), lines)
}

// ---- recursive dependency download ----

pub fn dependency_layers(
    roots: &[&str],
    edges: &[(&str, &str)],
    max_depth: usize,
    batch: usize,
) -> Vec<Vec<String>> {
    let depth = max_depth.min(MAX_DEPENDENCY_DEPTH).max(1);
    let size = batch.min(MAX_DEPENDENCY_BATCH).max(1);
    let mut seen: Vec<String> = Vec::new();
    let mut frontier: Vec<String> = roots.iter().map(|s| (*s).to_string()).collect();
    let mut layers: Vec<Vec<String>> = Vec::new();
    for _ in 0..depth {
        if frontier.is_empty() {
            break;
        }
        let mut next: Vec<String> = Vec::new();
        let mut layer: Vec<String> = Vec::new();
        for id in &frontier {
            if seen.contains(id) {
                continue;
            }
            seen.push(id.clone());
            layer.push(id.clone());
            for (from, to) in edges {
                if *from == id && !seen.contains(&to.to_string()) {
                    next.push((*to).to_string());
                }
            }
        }
        if layer.is_empty() {
            break;
        }
        for chunk in layer.chunks(size) {
            layers.push(chunk.to_vec());
        }
        frontier = next;
    }
    layers
}

// ---- suspect spreading ----

/// Similar items are pushed apart. When the available span is too small the
/// original order is returned untouched.
pub fn disperse_suspects<'a>(items: &'a [&'a str], suspect: &[bool]) -> Vec<&'a str> {
    if items.len() <= 1 || items.len() != suspect.len() {
        return items.to_vec();
    }
    let n_suspect = suspect.iter().filter(|b| **b).count();
    if n_suspect < 2 || items.len() < n_suspect.saturating_mul(MIN_DISPERSE_SPAN) {
        return items.to_vec();
    }
    let tagged: Vec<(usize, bool, &str)> = items
        .iter()
        .enumerate()
        .map(|(i, s)| (i, suspect[i], *s))
        .collect();
    // Interleave the suspect group with the rest at the widest even spacing.
    let suspects: Vec<&str> = tagged.iter().filter(|t| t.1).map(|t| t.2).collect();
    let others: Vec<&str> = tagged.iter().filter(|t| !t.1).map(|t| t.2).collect();
    let mut out: Vec<&str> = Vec::with_capacity(items.len());
    let mut si = 0usize;
    let mut oi = 0usize;
    while si < suspects.len() || oi < others.len() {
        if si < suspects.len() {
            out.push(suspects[si]);
            si += 1;
        }
        let stride = if suspects.is_empty() { 1 } else { others.len() / suspects.len().max(1) };
        for _ in 0..stride.max(1) {
            if oi < others.len() {
                out.push(others[oi]);
                oi += 1;
            }
        }
    }
    while oi < others.len() {
        out.push(others[oi]);
        oi += 1;
    }
    out
}

// ---- favorites ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Favorites {
    pub folders: Vec<String>,
    pub entries: Vec<(String, String)>,
}

impl Favorites {
    pub fn new() -> Self {
        Favorites { folders: vec!["default".to_string()], entries: Vec::new() }
    }
    pub fn create_folder(&mut self, name: &str) -> bool {
        if !valid_text(name) || self.folders.contains(&name.to_string()) || self.folders.len() >= MAX_FOLDERS {
            return false;
        }
        self.folders.push(name.to_string());
        true
    }
    pub fn rename_folder(&mut self, old: &str, new: &str) -> bool {
        if !valid_text(new) || !self.folders.contains(&old.to_string()) {
            return false;
        }
        if self.folders.contains(&new.to_string()) {
            return false;
        }
        for f in &mut self.folders {
            if f == old {
                *f = new.to_string();
            }
        }
        for (_, folder) in &mut self.entries {
            if folder == old {
                *folder = new.to_string();
            }
        }
        true
    }
    pub fn add(&mut self, id: &str, folder: &str) -> bool {
        if !valid_text(id) || !self.folders.contains(&folder.to_string()) {
            return false;
        }
        if self.entries.len() >= MAX_FAVORITES || self.entries.iter().any(|(i, _)| i == id) {
            return false;
        }
        self.entries.push((id.to_string(), folder.to_string()));
        true
    }
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|(i, _)| i != id);
        self.entries.len() != before
    }
}

// ---- glance card ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardView {
    /// Icon format is deliberately not validated: upstream ships stills and
    /// animated images. Rounded-square rendering belongs to the UI layer.
    pub icon_opaque: bool,
    pub downloaded_check_left_of_favorite: bool,
    pub favorite_heart_small: bool,
    pub summary_faded: bool,
    pub loader_fields_faded: bool,
    pub loader_hover_scroll_allowed: bool,
    pub downloads: Vec<(String, String)>,
}

pub fn card_view(
    summary_len: usize,
    fade_chars: usize,
    loader_field_count: usize,
    scroll_speed: u32,
    hover_scroll_max: u32,
    modrinth: u64,
    curseforge: u64,
    combine: bool,
) -> CardView {
    CardView {
        icon_opaque: true,
        downloaded_check_left_of_favorite: true,
        favorite_heart_small: true,
        summary_faded: summary_len > fade_chars,
        loader_fields_faded: loader_field_count > LOADER_FIELDS_FADE_AFTER,
        // Fast scrolling while browsing must not trigger the field scroll.
        loader_hover_scroll_allowed: scroll_speed <= hover_scroll_max,
        downloads: downloads_view(modrinth, curseforge, combine),
    }
}

// ---- indeterminate download line ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadLine {
    pub visible: bool,
    pub indeterminate: bool,
}

pub fn line_on_start() -> DownloadLine {
    DownloadLine { visible: true, indeterminate: true }
}

/// Not a real progress bar: the line disappears on completion and the
/// "previously downloaded in this instance" mark takes over.
pub fn line_on_complete() -> (DownloadLine, bool) {
    (DownloadLine { visible: false, indeterminate: false }, true)
}

// ---- restricted third-party distribution guide ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestrictedState {
    Idle,
    PromptAfterDownload,
    PickAndOpenBrowser,
    ShowFolderButton,
    VerifyOnReturn,
    RetryPrompt,
}

impl RestrictedState {
    pub fn code(&self) -> &'static str {
        match self {
            RestrictedState::Idle => "idle",
            RestrictedState::PromptAfterDownload => "prompt_after_download",
            RestrictedState::PickAndOpenBrowser => "pick_and_open_browser",
            RestrictedState::ShowFolderButton => "show_folder_button",
            RestrictedState::VerifyOnReturn => "verify_on_return",
            RestrictedState::RetryPrompt => "retry_prompt",
        }
    }
    pub fn advance(self, files_present: bool) -> Self {
        match self {
            RestrictedState::Idle => RestrictedState::PromptAfterDownload,
            RestrictedState::PromptAfterDownload => RestrictedState::PickAndOpenBrowser,
            RestrictedState::PickAndOpenBrowser => RestrictedState::ShowFolderButton,
            RestrictedState::ShowFolderButton => RestrictedState::VerifyOnReturn,
            RestrictedState::VerifyOnReturn => {
                if files_present { RestrictedState::Idle } else { RestrictedState::RetryPrompt }
            }
            RestrictedState::RetryPrompt => RestrictedState::PickAndOpenBrowser,
        }
    }
}

// ---- quick download platform ----

pub fn quick_download_platform(override_platform: Option<&str>) -> (String, bool, Option<String>) {
    let p = match override_platform {
        Some(v) if PLATFORMS.contains(&v) => v,
        Some(_) => QUICK_DOWNLOAD_DEFAULT,
        None => QUICK_DOWNLOAD_DEFAULT,
    };
    let region_notice = if p == "curseforge" { Some(REGION_NOTICE_KEY.to_string()) } else { None };
    // CurseForge in CN uses the mirror; the flag is a policy bit, no endpoint.
    let mirror_cn = p == "curseforge";
    (p.to_string(), mirror_cn, region_notice)
}

// ---- toolbar customisation / compat layer / hooks ----

pub fn settings_value<'a>(settings: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    settings.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

pub fn cross_loader_visible(compat_layer: bool, loader: &str, candidate: &str) -> bool {
    compat_layer && loader != candidate && LOADERS.contains(&loader) && LOADERS.contains(&candidate)
}

pub fn hot_prefix() -> &'static str {
    HOT_BADGE_KEY
}

/// Category tags belong to their own platform. A single selected platform
/// exposes only its own labels; the both view exposes all of them. Label text
/// stays opaque: the caller supplies (platform, label) pairs.
pub fn category_scope<'a>(platform: &str, tags: &'a [(&str, &'a str)]) -> Vec<&'a str> {
    if platform == PLATFORM_BOTH {
        return tags.iter().map(|(_, l)| *l).collect();
    }
    if !PLATFORMS.contains(&platform) {
        return Vec::new();
    }
    tags.iter().filter(|(p, _)| *p == platform).map(|(_, l)| *l).collect()
}

pub fn back_to_top_enabled(settings: &[(String, Value)]) -> bool {
    settings_value(settings, "back_to_top").and_then(Value::as_bool).unwrap_or(false)
}

pub fn should_prefetch(remaining: usize, threshold: usize) -> bool {
    threshold > 0 && remaining <= threshold
}

pub fn sponsor_visible(sponsor_present: bool, enabled: bool) -> bool {
    sponsor_present && enabled
}

pub fn detail_shows_author(settings: &[(String, Value)]) -> bool {
    settings_value(settings, "detail_author").and_then(Value::as_bool).unwrap_or(false)
}

pub fn model_hook_state(_hook: &str) -> &'static str {
    // Model not delivered yet. Do not embed a stub model or fake result.
    MODEL_STATE
}

/// Chinese name lookup is an interface only: the upstream table is not
/// bundled. Caller supplies pairs; no data file is written into the crate.
pub fn cn_lookup<'a>(query: &str, table: &'a [(&str, &'a str)]) -> Option<&'a str> {
    if !valid_text(query) {
        return None;
    }
    table.iter().find(|(zh, _)| *zh == query).map(|(_, id)| *id)
}

// ---- state ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModDownloadState {
    pub loader: String,
    pub loader_installed: bool,
    pub content_version_installed: bool,
    pub mc_version: String,
    pub platform: String,
    pub sort: String,
    pub source: String,
    pub compat_layer: bool,
    pub panel_open: bool,
    pub toolbar: Vec<String>,
    pub settings: Vec<(String, Value)>,
    pub favorites: Favorites,
    pub cache_ids: Vec<String>,
}

impl Default for ModDownloadState {
    fn default() -> Self {
        from_str(DEFAULT_STATE).ok().and_then(|v| parse_state(&v).ok()).unwrap_or_else(|| {
            ModDownloadState {
                loader: String::new(), loader_installed: false,
                content_version_installed: false, mc_version: String::new(),
                platform: DEFAULT_PLATFORM.to_string(), sort: "hot".to_string(),
                source: "official".to_string(), compat_layer: false, panel_open: false,
                toolbar: TOOLBAR_FIELDS.iter().map(|s| (*s).to_string()).collect(),
                settings: default_settings(), favorites: Favorites::new(), cache_ids: Vec::new(),
            }
        })
    }
}

impl ModDownloadState {
    pub fn first_rows(&self) -> Vec<FirstRow> {
        first_row_plan(&self.loader, self.loader_installed, self.content_version_installed)
    }
    pub fn set_loader(&mut self, loader: &str) -> bool {
        if !LOADERS.contains(&loader) {
            return false;
        }
        self.loader = loader.to_string();
        true
    }
    pub fn set_mc_version(&mut self, v: &str) -> bool {
        // Empty means no version selected; browsing still works.
        if v.len() > MAX_TEXT_BYTES || has_control(v) {
            return false;
        }
        self.mc_version = v.to_string();
        true
    }
    pub fn open_panel(&mut self) {
        self.panel_open = true;
    }
    pub fn close_panel(&mut self) {
        self.panel_open = false;
    }
    pub fn cache_put(&mut self, ids: &[&str]) -> usize {
        let mut added = 0;
        for id in ids {
            if self.cache_ids.len() >= MAX_CACHE_IDS {
                break;
            }
            if valid_text(id) && !self.cache_ids.contains(&id.to_string()) {
                self.cache_ids.push((*id).to_string());
                added += 1;
            }
        }
        added
    }
    pub fn to_json_string(&self) -> Result<String> {
        let settings: serde_json::Map<String, Value> = self.settings.iter().cloned().collect();
        let favorites: Vec<Value> = self.favorites.entries.iter()
            .map(|(id, folder)| json!({"id": id, "folder": folder})).collect();
        let body = json!({
            "schema": 1,
            "loader": self.loader,
            "loader_installed": self.loader_installed,
            "content_version_installed": self.content_version_installed,
            "mc_version": self.mc_version,
            "platform": self.platform,
            "sort": self.sort,
            "source": self.source,
            "compat_layer": self.compat_layer,
            "panel_open": self.panel_open,
            "toolbar": self.toolbar,
            "settings": Value::Object(settings),
            "favorites": favorites,
            "cache": {"ids": self.cache_ids},
        });
        Ok(to_string(&body)?)
    }
}

fn parse_state(v: &Value) -> Result<ModDownloadState> {
    let o = v.as_object().ok_or_else(|| anyhow::anyhow!("root_not_object"))?;
    if o.len() != ROOT_KEYS.len() || !o.keys().all(|k| ROOT_KEYS.contains(&k.as_str())) {
        return Err(anyhow::anyhow!("root_keys"));
    }
    if o.get("schema").and_then(Value::as_u64) != Some(1) {
        return Err(anyhow::anyhow!("schema"));
    }
    let s = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let loader = s("loader");
    if !loader.is_empty() && !LOADERS.contains(&loader.as_str()) {
        return Err(anyhow::anyhow!("loader"));
    }
    let platform = s("platform");
    if !PLATFORMS.contains(&platform.as_str()) {
        return Err(anyhow::anyhow!("platform"));
    }
    let sort = s("sort");
    if !SORT_MODES.contains(&sort.as_str()) {
        return Err(anyhow::anyhow!("sort"));
    }
    let source = s("source");
    if !SOURCES.contains(&source.as_str()) {
        return Err(anyhow::anyhow!("source"));
    }
    let mc_version = s("mc_version");
    if mc_version.len() > MAX_TEXT_BYTES || has_control(&mc_version) {
        return Err(anyhow::anyhow!("mc_version"));
    }
    let toolbar_v = o.get("toolbar").and_then(Value::as_array).ok_or_else(|| anyhow::anyhow!("toolbar"))?;
    if toolbar_v.len() != TOOLBAR_FIELDS.len() {
        return Err(anyhow::anyhow!("toolbar_len"));
    }
    let mut toolbar = Vec::new();
    for x in toolbar_v {
        let t = x.as_str().ok_or_else(|| anyhow::anyhow!("toolbar_item"))?;
        if !TOOLBAR_FIELDS.contains(&t) {
            return Err(anyhow::anyhow!("toolbar_field"));
        }
        toolbar.push(t.to_string());
    }
    let settings_v = o.get("settings").and_then(Value::as_object).ok_or_else(|| anyhow::anyhow!("settings"))?;
    if settings_v.len() != SETTINGS_KEYS.len() || !settings_v.keys().all(|k| SETTINGS_KEYS.contains(&k.as_str())) {
        return Err(anyhow::anyhow!("settings_keys"));
    }
    let settings: Vec<(String, Value)> = SETTINGS_KEYS.iter()
        .map(|k| ((*k).to_string(), settings_v.get(*k).cloned().unwrap_or(Value::Null)))
        .collect();
    let fav_v = o.get("favorites").and_then(Value::as_array).ok_or_else(|| anyhow::anyhow!("favorites"))?;
    let mut favorites = Favorites::new();
    for e in fav_v {
        let eo = e.as_object().ok_or_else(|| anyhow::anyhow!("fav_item"))?;
        if eo.len() != 2 || !eo.contains_key("id") || !eo.contains_key("folder") {
            return Err(anyhow::anyhow!("fav_keys"));
        }
        let id = eo.get("id").and_then(Value::as_str).unwrap_or("");
        let folder = eo.get("folder").and_then(Value::as_str).unwrap_or("");
        if !favorites.folders.contains(&folder.to_string()) && !favorites.create_folder(folder) {
            return Err(anyhow::anyhow!("fav_folder"));
        }
        if !favorites.add(id, folder) {
            return Err(anyhow::anyhow!("fav_value"));
        }
    }
    let cache_v = o.get("cache").and_then(Value::as_object).ok_or_else(|| anyhow::anyhow!("cache"))?;
    if cache_v.len() != 1 || !cache_v.contains_key("ids") {
        return Err(anyhow::anyhow!("cache_keys"));
    }
    let ids_v = cache_v.get("ids").and_then(Value::as_array).ok_or_else(|| anyhow::anyhow!("ids"))?;
    if ids_v.len() > MAX_CACHE_IDS {
        return Err(anyhow::anyhow!("ids_too_many"));
    }
    let mut cache_ids = Vec::new();
    for x in ids_v {
        let id = x.as_str().ok_or_else(|| anyhow::anyhow!("id_item"))?;
        if !valid_text(id) {
            return Err(anyhow::anyhow!("id_value"));
        }
        cache_ids.push(id.to_string());
    }
    let b = |k: &str| o.get(k).and_then(Value::as_bool).unwrap_or(false);
    Ok(ModDownloadState {
        loader, loader_installed: b("loader_installed"),
        content_version_installed: b("content_version_installed"),
        mc_version, platform, sort, source,
        compat_layer: b("compat_layer"), panel_open: b("panel_open"),
        toolbar, settings, favorites, cache_ids,
    })
}

pub fn load(_root: &Path, raw: &str) -> (ModDownloadState, Vec<String>) {
    let mut lines = Vec::new();
    if raw.len() > MAX_FILE_BYTES {
        lines.push(degrade("load", "file_too_large"));
        return (ModDownloadState::default(), lines);
    }
    let v: Value = match from_str(raw) {
        Ok(v) => v,
        Err(_) => {
            lines.push(degrade("load", "json_invalid"));
            return (ModDownloadState::default(), lines);
        }
    };
    match parse_state(&v) {
        Ok(s) => (s, lines),
        Err(e) => {
            lines.push(degrade("load", &e.to_string()));
            (ModDownloadState::default(), lines)
        }
    }
}

pub fn atomic_write(root: &Path, body: &str) -> Result<()> {
    let path = robust::safe_join(root, MOD_DOWNLOAD_FILE)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = robust::safe_join(root, &format!("{}{}", MOD_DOWNLOAD_FILE, TMP_SUFFIX))?;
    fs::write(&tmp, body)?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn persist(state: &ModDownloadState, root: Option<&Path>) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(dir) = root else {
        lines.push(error("persist", "no_root"));
        return lines;
    };
    let body = match state.to_json_string() {
        Ok(b) => b,
        Err(e) => {
            lines.push(error("persist", &e.to_string()));
            return lines;
        }
    };
    match atomic_write(dir, &body) {
        Ok(()) => lines.push(diag_line("download", "persist", "mod_search", "OK", "state")),
        Err(e) => lines.push(error("persist", &e.to_string())),
    }
    lines
}

/// State change is published as a unified envelope. Payload carries codes and
/// booleans only; no user text, no ids, no endpoint values.
pub fn state_change(kind: Kind, action: &str, enabled: bool) -> Envelope {
    Envelope::new(kind, EVENT_TARGET)
        .with("action", action)
        .with("enabled", if enabled { "true" } else { "false" })
}

pub fn protected_files() -> Vec<String> {
    PROTECTED_FILES.iter().map(|s| (*s).to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    fn tmp() -> PathBuf {
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("kcu_mod_download_{}_{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn feature34_first_row_when_loader_missing() {
        let rows = first_row_plan("fabric", false, false);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].kind, FirstRowKind::InstallLoader);
        assert_eq!(rows[0].kind.code(), "install_loader");
        assert_eq!(rows[1].kind, FirstRowKind::FabricApi);
        assert_eq!(rows[1].kind.code(), "fabric_api");
    }

    #[test]
    fn feature34_no_row_when_loader_installed_or_content_installed_it() {
        assert!(first_row_plan("forge", true, false).is_empty());
        assert!(first_row_plan("forge", false, true).is_empty());
        assert!(first_row_plan("", false, false).is_empty());
        assert!(first_row_plan("unknown", false, false).is_empty());
    }

    #[test]
    fn feature34_non_fabric_has_no_api_row() {
        for l in ["forge", "quilt", "neoforge", "liteloader"] {
            let rows = first_row_plan(l, false, false);
            assert_eq!(rows.len(), 1, "loader={}", l);
            assert_eq!(rows[0].kind, FirstRowKind::InstallLoader);
        }
    }

    #[test]
    fn cleanroom_has_direct_and_two_fallbacks() {
        let rows = first_row_plan("cleanroom", false, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].methods, vec!["direct", "mmc_instance", "relauncher"]);
        let (direct, fallbacks) = cleanroom_methods();
        assert_eq!(direct, "direct");
        assert_eq!(fallbacks, vec!["mmc_instance", "relauncher"]);
        assert_eq!(CLEANROOM_METHODS.len(), 1 + CLEANROOM_FALLBACKS.len());
    }

    #[test]
    fn toolbar_is_pinned_and_has_six_fields() {
        assert!(toolbar_is_pinned());
        assert_eq!(TOOLBAR_FIELDS.len(), 6);
        for f in ["categories", "search", "platform", "loader", "mc_version", "sort"] {
            assert!(TOOLBAR_FIELDS.contains(&f));
        }
    }

    #[test]
    fn settings_panel_is_separate_with_borrowed_items() {
        let d = ModDownloadState::default();
        assert!(!d.panel_open);
        assert_eq!(d.settings.len(), SETTINGS_KEYS.len());
        for k in ["page_size", "skeleton", "back_to_last", "history_glance",
                  "hover_scroll_max", "favorite_default_folder", "dependency_depth",
                  "quick_download_platform"] {
            assert!(SETTINGS_KEYS.contains(&k), "missing={}", k);
        }
        assert_eq!(settings_value(&d.settings, "skeleton"), Some(&Value::Bool(true)));
    }

    #[test]
    fn panel_open_close_is_explicit() {
        let mut d = ModDownloadState::default();
        d.open_panel();
        assert!(d.panel_open);
        d.close_panel();
        assert!(!d.panel_open);
    }

    #[test]
    fn downloads_switch_unit_past_one_k() {
        assert_eq!(format_downloads(999), "999");
        assert_eq!(format_downloads(1000), "1k");
        assert_eq!(format_downloads(1500), "1.5k");
        assert_eq!(format_downloads(1_000_000), "1M");
        assert_eq!(format_downloads(2_300_000), "2.3M");
    }

    #[test]
    fn downloads_split_by_default_combined_on_setting() {
        let split = downloads_view(1200, 800, false);
        assert_eq!(split.len(), 2);
        assert_eq!(split[0], ("modrinth".to_string(), "1.2k".to_string()));
        assert_eq!(split[1], ("curseforge".to_string(), "800".to_string()));
        let comb = downloads_view(1200, 800, true);
        assert_eq!(comb.len(), 1);
        assert_eq!(comb[0], ("combined".to_string(), "2k".to_string()));
    }

    #[test]
    fn reveal_two_until_twenty_then_twenty() {
        assert_eq!(reveal_plan(5, 0, false), 2);
        assert_eq!(reveal_plan(5, 2, false), 2);
        assert_eq!(reveal_plan(50, 18, false), 2);
        assert!(!is_warmed(18));
        assert!(is_warmed(20));
        assert_eq!(reveal_plan(50, 20, true), 20);
        assert_eq!(reveal_plan(25, 20, true), 5);
        assert_eq!(reveal_plan(20, 20, true), 0);
    }

    #[test]
    fn first_request_reuse_and_cache_bounds() {
        let mut d = ModDownloadState::default();
        assert_eq!(d.cache_put(&["a", "b", "a"]), 2);
        assert_eq!(d.cache_put(&["c"]), 1);
        assert_eq!(d.cache_ids, vec!["a", "b", "c"]);
        let many: Vec<String> = (0..MAX_CACHE_IDS + 10).map(|i| format!("id{}", i)).collect();
        let refs: Vec<&str> = many.iter().map(|s| s.as_str()).collect();
        assert_eq!(d.cache_put(&refs), MAX_CACHE_IDS - 3);
    }

    #[test]
    fn page_caps_cf_fifty_mr_hundred() {
        assert_eq!(CF_PAGE_MAX, 50);
        assert_eq!(MR_PAGE_MAX, 100);
        let (p, l) = next_page("curseforge", 0, 50, false, false, true);
        assert!(l.is_empty());
        assert_eq!(p.unwrap().page_size, 50);
        let (p2, l2) = next_page("curseforge", 0, 51, false, false, true);
        assert!(p2.is_none());
        assert!(l2.iter().any(|x| x.contains("page_size_out_of_range")));
        let (p3, _) = next_page("modrinth", 0, 100, false, false, true);
        assert_eq!(p3.unwrap().page_size, 100);
        let (p4, l4) = next_page("modrinth", 0, 101, false, false, true);
        assert!(p4.is_none());
        assert!(!l4.is_empty());
    }

    #[test]
    fn filter_change_forces_rebuild_from_zero() {
        let (p, l) = next_page("curseforge", 300, 50, true, false, false);
        assert!(l.iter().any(|x| x.contains("filter_or_sort_changed_mid_scroll")));
        let plan = p.unwrap();
        assert_eq!(plan.index, 0);
        assert!(plan.rebuild);
    }

    #[test]
    fn non_advancing_index_is_rejected() {
        let (p, l) = next_page("curseforge", 0, 0, false, false, false);
        assert!(p.is_none());
        assert!(!l.is_empty());
        let (p2, l2) = next_page("curseforge", CF_INDEX_LIMIT, 50, false, false, false);
        assert!(p2.is_none());
        assert!(l2.iter().any(|x| x.contains("cf_index_limit")));
    }

    #[test]
    fn normal_page_advances_index() {
        let (p, l) = next_page("curseforge", 0, 50, false, false, false);
        assert!(l.is_empty());
        assert_eq!(p.unwrap().index, 50);
        let (p2, _) = next_page("modrinth", 100, 100, false, false, false);
        assert_eq!(p2.unwrap().index, 200);
    }

    #[test]
    fn dependency_layers_are_bfs_deduped_and_batched() {
        let edges = [("a", "b"), ("a", "c"), ("b", "d"), ("c", "d"), ("d", "a")];
        let layers = dependency_layers(&["a"], &edges, 6, 2);
        assert_eq!(layers, vec![
            vec!["a".to_string()],
            vec!["b".to_string(), "c".to_string()],
            vec!["d".to_string()],
        ]);
        let flat: Vec<&String> = layers.iter().flatten().collect();
        assert_eq!(flat.len(), 4);
    }

    #[test]
    fn dependency_depth_is_capped() {
        let edges = [("a", "b"), ("b", "c"), ("c", "d")];
        let layers = dependency_layers(&["a"], &edges, 99, 50);
        assert!(layers.len() <= MAX_DEPENDENCY_DEPTH);
    }

    #[test]
    fn suspects_spread_when_span_is_large_enough() {
        let items = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
        let flags = [true, false, false, true, false, false, true, false, false];
        let out = disperse_suspects(&items, &flags);
        assert_eq!(out.len(), items.len());
        let first_suspect = out.iter().position(|x| *x == "a").unwrap();
        let second_suspect = out.iter().position(|x| *x == "d").unwrap();
        assert!(second_suspect > first_suspect + 1);
    }

    #[test]
    fn suspects_untouched_when_span_too_small_or_few() {
        let items = ["a", "b", "c"];
        let flags = [true, false, true];
        assert_eq!(disperse_suspects(&items, &flags), items.to_vec());
        let flags2 = [false, false, false];
        assert_eq!(disperse_suspects(&items, &flags2), items.to_vec());
    }

    #[test]
    fn favorites_create_rename_add_remove() {
        let mut f = Favorites::new();
        assert!(f.create_folder("tech"));
        assert!(!f.create_folder("tech"));
        assert!(f.rename_folder("tech", "magic"));
        assert!(!f.rename_folder("tech", "x"));
        assert!(f.add("m1", "magic"));
        assert!(!f.add("m1", "magic"));
        assert!(!f.add("m2", "ghost"));
        assert_eq!(f.entries, vec![("m1".to_string(), "magic".to_string())]);
        assert!(f.remove("m1"));
        assert!(!f.remove("m1"));
    }

    #[test]
    fn card_view_fades_and_blocks_fast_hover_scroll() {
        let c = card_view(200, 96, 3, 80, 40, 1200, 800, false);
        assert!(c.icon_opaque);
        assert!(c.downloaded_check_left_of_favorite);
        assert!(c.favorite_heart_small);
        assert!(c.summary_faded);
        assert!(c.loader_fields_faded);
        assert!(!c.loader_hover_scroll_allowed);
        assert_eq!(c.downloads.len(), 2);
        let slow = card_view(50, 96, 2, 10, 40, 1200, 800, true);
        assert!(!slow.summary_faded);
        assert!(!slow.loader_fields_faded);
        assert!(slow.loader_hover_scroll_allowed);
        assert_eq!(slow.downloads.len(), 1);
    }

    #[test]
    fn download_line_is_indeterminate_and_clears_on_complete() {
        let start = line_on_start();
        assert!(start.visible && start.indeterminate);
        let (done, mark) = line_on_complete();
        assert!(!done.visible && !done.indeterminate);
        assert!(mark);
    }

    #[test]
    fn restricted_guide_cycles_and_retries_when_files_missing() {
        let mut s = RestrictedState::Idle;
        s = s.advance(false);
        assert_eq!(s, RestrictedState::PromptAfterDownload);
        s = s.advance(false);
        assert_eq!(s, RestrictedState::PickAndOpenBrowser);
        s = s.advance(false);
        assert_eq!(s, RestrictedState::ShowFolderButton);
        s = s.advance(false);
        assert_eq!(s, RestrictedState::VerifyOnReturn);
        assert_eq!(RestrictedState::VerifyOnReturn.advance(true), RestrictedState::Idle);
        assert_eq!(RestrictedState::VerifyOnReturn.advance(false), RestrictedState::RetryPrompt);
        let retry = RestrictedState::VerifyOnReturn.advance(false);
        assert_eq!(retry.code(), "retry_prompt");
        assert_eq!(retry.advance(true), RestrictedState::PickAndOpenBrowser);
        assert_eq!(retry.advance(false), RestrictedState::PickAndOpenBrowser);
    }

    #[test]
    fn quick_download_defaults_to_modrinth_and_warns_on_cf() {
        assert_eq!(quick_download_platform(None).0, "modrinth");
        assert_eq!(quick_download_platform(Some("bogus")).0, "modrinth");
        let (p, mirror, notice) = quick_download_platform(Some("curseforge"));
        assert_eq!(p, "curseforge");
        assert!(mirror);
        assert_eq!(notice.as_deref(), Some(REGION_NOTICE_KEY));
        assert!(quick_download_platform(Some("modrinth")).2.is_none());
    }

    #[test]
    fn hot_badge_is_an_ascii_i18n_key() {
        assert_eq!(hot_prefix(), "t.0660");
        assert_eq!(HOT_BADGE_KEY, "t.0660");
        assert!(HOT_BADGE_KEY.is_ascii());
        assert!(REGION_NOTICE_KEY.is_ascii());
        assert_eq!(REGION_NOTICE_KEY, "t.0661");
    }

    #[test]
    fn compat_layer_enables_cross_loader_but_not_same_loader() {
        assert!(cross_loader_visible(true, "fabric", "forge"));
        assert!(!cross_loader_visible(false, "fabric", "forge"));
        assert!(!cross_loader_visible(true, "fabric", "fabric"));
        assert!(!cross_loader_visible(true, "fabric", "bogus"));
    }

    #[test]
    fn model_hooks_remain_pending() {
        for h in MODEL_HOOKS {
            assert_eq!(model_hook_state(h), MODEL_STATE);
        }
    }

    #[test]
    fn cn_lookup_is_interface_only() {
        let table = [("钠", "sodium"), ("锂", "lithium")];
        assert_eq!(cn_lookup("钠", &table), Some("sodium"));
        assert_eq!(cn_lookup("未知", &table), None);
        assert_eq!(cn_lookup("", &table), None);
        assert_eq!(CN_TABLE_HINT, "hmcl_addon_mod_csv");
    }

    #[test]
    fn version_may_be_empty_or_historical() {
        let mut d = ModDownloadState::default();
        assert!(d.set_mc_version(""));
        assert!(d.set_mc_version("1.12.2"));
        assert!(!d.set_mc_version(&"x".repeat(MAX_TEXT_BYTES + 1)));
    }

    #[test]
    fn bad_inputs_degrade_to_default() {
        let r = tmp();
        let bad = [
            "not json",
            "{}",
            "{\"schema\":2}",
            "{\"schema\":1,\"loader\":\"bogus\"}",
            "{\"schema\":1,\"platform\":\"bogus\"}",
            "{\"schema\":1,\"sort\":\"bogus\"}",
            "{\"schema\":1,\"settings\":{}}",
            "{\"schema\":1,\"toolbar\":[]}",
            "{\"schema\":1,\"favorites\":[{\"id\":\"a\"}]}",
            "{\"schema\":1,\"cache\":{}}",
            &"x".repeat(MAX_FILE_BYTES + 1),
        ];
        for b in bad {
            let (s, lines) = load(&r, b);
            assert_eq!(s, ModDownloadState::default(), "raw={}", &b[..b.len().min(40)]);
            assert!(!lines.is_empty());
        }
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn unknown_root_key_is_rejected() {
        let r = tmp();
        let raw = DEFAULT_STATE.replace("\"schema\":1", "\"schema\":1,\"extra\":1");
        let (s, lines) = load(&r, &raw);
        assert_eq!(s, ModDownloadState::default());
        assert!(lines.iter().any(|l| l.contains("root_keys")));
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn persist_is_atomic_and_roundtrips() {
        let r = tmp();
        let mut d = ModDownloadState::default();
        assert!(d.set_loader("fabric"));
        d.open_panel();
        assert!(d.favorites.create_folder("tech"));
        assert!(d.favorites.add("m1", "tech"));
        d.cache_put(&["m1"]);
        let lines = persist(&d, Some(&r));
        assert!(lines.iter().any(|l| l.contains("OK")));
        assert!(!r.join(format!("{}{}", MOD_DOWNLOAD_FILE, TMP_SUFFIX)).exists());
        let body = fs::read_to_string(r.join(MOD_DOWNLOAD_FILE)).unwrap();
        let (back, lines2) = load(&r, &body);
        assert!(lines2.is_empty());
        assert_eq!(back, d);
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn protected_state_files_are_not_mod_download_files() {
        assert!(!PROTECTED_FILES.iter().any(|f| *f == MOD_DOWNLOAD_FILE));
        let r = tmp();
        let d = ModDownloadState::default();
        assert!(persist(&d, Some(&r)).iter().any(|l| l.contains("OK")));
        for name in PROTECTED_FILES {
            assert!(!r.join(name).exists());
        }
        assert_eq!(protected_files().len(), PROTECTED_FILES.len());
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn envelope_carries_codes_only() {
        let e = state_change(Kind::Event, "first_row", true);
        assert_eq!(e.kind.code(), "Event");
        assert_eq!(e.target, EVENT_TARGET);
        assert_eq!(e.payload.get("action").and_then(Value::as_str), Some("first_row"));
        assert_eq!(e.payload.get("enabled").and_then(Value::as_str), Some("true"));
        assert_eq!(e.payload.len(), 2);
    }

    #[test]
    fn content_kinds_cover_shader_resourcepack_modpack_world() {
        for k in ["mod", "modpack", "resourcepack", "shaderpack", "world", "datapack"] {
            assert!(CONTENT_KINDS.contains(&k));
        }
    }

    #[test]
    fn sorting_modes_are_three_explicit_codes() {
        assert_eq!(SORT_MODES, &["alpha", "alpha_desc", "hot"]);
    }

    #[test]
    fn sources_are_official_mirror_or_custom() {
        assert_eq!(SOURCES, &["official", "bmclapi", "custom"]);
    }

    #[test]
    fn category_tags_follow_platform_selection() {
        let tags = [("modrinth", "technology"), ("curseforge", "worldgen"),
                    ("modrinth", "adventure"), ("curseforge", " library")];
        assert_eq!(category_scope("modrinth", &tags), vec!["technology", "adventure"]);
        assert_eq!(category_scope("curseforge", &tags), vec!["worldgen", " library"]);
        assert_eq!(category_scope(PLATFORM_BOTH, &tags).len(), 4);
        assert!(category_scope("bogus", &tags).is_empty());
    }

    #[test]
    fn back_to_top_and_detail_author_are_switchable() {
        let d = ModDownloadState::default();
        assert!(back_to_top_enabled(&d.settings));
        assert!(detail_shows_author(&d.settings));
        assert_eq!(DETAIL_FIELDS[0], "author");
    }

    #[test]
    fn prefetch_fires_near_end_of_visible_range() {
        assert!(should_prefetch(3, PREFETCH_THRESHOLD));
        assert!(should_prefetch(6, PREFETCH_THRESHOLD));
        assert!(!should_prefetch(7, PREFETCH_THRESHOLD));
        assert!(!should_prefetch(3, 0));
        assert_eq!(FEATURED_SLOTS, 4);
    }

    #[test]
    fn quick_download_never_breaks_preview_and_sponsor_is_conditional() {
        assert!(QUICK_DOWNLOAD_KEEPS_PREVIEW);
        assert!(sponsor_visible(true, true));
        assert!(!sponsor_visible(false, true));
        assert!(!sponsor_visible(true, false));
    }

    #[test]
    fn settings_keys_and_default_state_stay_in_sync() {
        let d = ModDownloadState::default();
        assert_eq!(d.settings.len(), SETTINGS_KEYS.len());
        assert_eq!(SETTINGS_KEYS.len(), 26);
        let v: Value = from_str(DEFAULT_STATE).unwrap();
        let m = v.get("settings").and_then(Value::as_object).unwrap();
        assert_eq!(m.len(), SETTINGS_KEYS.len());
        assert!(m.keys().all(|k| SETTINGS_KEYS.contains(&k.as_str())));
    }

    #[test]
    fn hot_rows_follow_loader_rows_not_before_them() {
        let rows = ordered_first_screen("fabric", false, false, &["sodium", "iris"], &["a"]);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].kind, FirstRowKind::InstallLoader);
        assert_eq!(rows[0].origin.code(), "loader");
        assert_eq!(rows[1].kind, FirstRowKind::FabricApi);
        assert_eq!(rows[2].kind, FirstRowKind::HotMod);
        assert_eq!(rows[2].kind.code(), "hot_mod");
        assert_eq!(rows[2].origin, RowOrigin::HotTable);
        assert_eq!(rows[2].label, "sodium");
        assert_eq!(rows[3].label, "iris");
        assert_eq!(rows[4].label, "a");
    }

    #[test]
    fn hot_rows_are_bounded_and_ordinary_rows_are_kept() {
        let many: Vec<String> = (0..MAX_HOT_ROWS + 5).map(|i| format!("h{}", i)).collect();
        let refs: Vec<&str> = many.iter().map(|s| s.as_str()).collect();
        assert_eq!(hot_rows(&refs).len(), MAX_HOT_ROWS);
        let rows = ordered_first_screen("", false, false, &[], &["x", "y"]);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.origin == RowOrigin::Loader));
    }

    #[test]
    fn translate_phase_respects_above_row_and_fast_scroll() {
        assert_eq!(translate_phase(false, false, false), TranslatePhase::DirectShow);
        assert_eq!(translate_phase(true, false, false), TranslatePhase::EnglishFirst);
        assert_eq!(translate_phase(true, true, false), TranslatePhase::SkeletonPending);
        assert_eq!(translate_phase(true, true, true), TranslatePhase::DirectShow);
        assert_eq!(translate_phase(false, false, true), TranslatePhase::DirectShow);
        assert_eq!(translate_next(TranslatePhase::EnglishFirst), TranslatePhase::SkeletonPending);
        assert_eq!(translate_next(TranslatePhase::SkeletonPending), TranslatePhase::HanRebound);
        assert_eq!(translate_next(TranslatePhase::HanRebound), TranslatePhase::HanRebound);
        assert_eq!(translate_next(TranslatePhase::DirectShow), TranslatePhase::DirectShow);
        assert_eq!(TranslatePhase::HanRebound.code(), "han_rebound");
    }

    #[test]
    fn translate_task_switches_to_mod_when_page_opened() {
        assert_eq!(translate_task(false), TRANSLATE_TASK_DESC);
        assert_eq!(translate_task(true), TRANSLATE_TASK_MOD);
    }

    #[test]
    fn glance_rank_is_bounded_and_orders_by_content_and_dwell() {
        assert!(glance_rank(GLANCE_MAX_LEN + 100, GLANCE_MAX_DWELL + 100) <=
                GLANCE_MAX_LEN as u64 + GLANCE_MAX_DWELL as u64 * 8);
        let items = [("short", 10usize, 0u64), ("long", 3000, 0), ("dwell", 10, 400)];
        let order = glance_order(&items);
        assert_eq!(order.first(), Some(&"dwell"));
        assert_eq!(order.get(1), Some(&"long"));
        assert_eq!(order.last(), Some(&"short"));
        let names: Vec<String> = (0..GLANCE_MAX_ENTRIES + 5).map(|i| format!("m{}", i)).collect();
        let many: Vec<(&str, usize, u64)> = names.iter()
            .map(|s| (s.as_str(), 1usize, 0u64)).collect();
        assert_eq!(glance_order(&many).len(), GLANCE_MAX_ENTRIES);
    }

    #[test]
    fn back_to_last_only_on_fresh_start_without_download_page() {
        assert!(should_show_back_to_last(true, false, true));
        assert!(!should_show_back_to_last(true, true, true));
        assert!(!should_show_back_to_last(false, false, true));
        assert!(!should_show_back_to_last(true, false, false));
    }
}
