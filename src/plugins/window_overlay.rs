//! 102: window overlay layers.
//!
//! Distinct from the data overlay in 101 (`map.seed`): these are visual
//! layers stacked over a window. The underlying window content is never
//! edited; `compose` only returns the ordered layer stack and the top id.
use crate::plugins::util::{payload_size, valid_id, MAX_PAYLOAD_BYTES};

/// Only the two core families are withheld for windows. `host.main` is the
/// host's own main window and is exactly what a plugin may decorate.
fn reserved_window(w: &str) -> bool {
    w.starts_with("core.locked.") || w.starts_with("core.secure.")
}
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const MAX_WINDOW_LAYERS: usize = 128;
pub const MAX_LAYERS_PER_PLUGIN: usize = 16;
pub const MAX_COORD: i32 = 100_000;
pub const HOST_WINDOW: &str = "host.main";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowResult {
    Ok,
    InvalidId,
    Withheld,
    Duplicate,
    TooMany,
    InvalidRect,
    InvalidOpacity,
    PayloadTooLarge,
}

impl WindowResult {
    pub fn code(&self) -> &'static str {
        match self {
            WindowResult::Ok => "ok",
            WindowResult::InvalidId => "invalid_id",
            WindowResult::Withheld => "withheld",
            WindowResult::Duplicate => "duplicate",
            WindowResult::TooMany => "too_many",
            WindowResult::InvalidRect => "invalid_rect",
            WindowResult::InvalidOpacity => "invalid_opacity",
            WindowResult::PayloadTooLarge => "payload_too_large",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowLayer {
    pub window: String,
    pub layer_id: String,
    pub provider: String,
    pub z: i32,
    /// x, y, width, height in screen points.
    pub rect: [i32; 4],
    pub opacity: u8,
    pub click_through: bool,
    pub payload: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowView {
    pub window: String,
    /// Lowest z first, highest z last.
    pub layers: Vec<WindowLayer>,
    pub top: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct WindowOverlayRegistry {
    layers: BTreeMap<String, Vec<WindowLayer>>,
}

impl WindowOverlayRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(
        &mut self,
        window: &str,
        layer_id: &str,
        provider: &str,
        z: i32,
        rect: [i32; 4],
        opacity: u8,
        click_through: bool,
        payload: Value,
    ) -> WindowResult {
        if !valid_id(window) || !valid_id(layer_id) || !valid_id(provider) {
            return WindowResult::InvalidId;
        }
        if reserved_window(window) {
            return WindowResult::Withheld;
        }
        let [x, y, w, h] = rect;
        if w <= 0 || h <= 0 || x < 0 || y < 0 || x > MAX_COORD || y > MAX_COORD
            || w > MAX_COORD || h > MAX_COORD
        {
            return WindowResult::InvalidRect;
        }
        if opacity > 100 {
            return WindowResult::InvalidOpacity;
        }
        if payload_size(&payload) > MAX_PAYLOAD_BYTES {
            return WindowResult::PayloadTooLarge;
        }
        let total: usize = self.layers.values().map(|v| v.len()).sum();
        if total >= MAX_WINDOW_LAYERS {
            return WindowResult::TooMany;
        }
        let owned = self
            .layers
            .values()
            .flat_map(|v| v.iter())
            .filter(|l| l.provider == provider)
            .count();
        if owned >= MAX_LAYERS_PER_PLUGIN {
            return WindowResult::TooMany;
        }
        let list = self.layers.entry(window.to_string()).or_default();
        if list.iter().any(|l| l.layer_id == layer_id && l.provider == provider) {
            return WindowResult::Duplicate;
        }
        list.push(WindowLayer {
            window: window.to_string(),
            layer_id: layer_id.to_string(),
            provider: provider.to_string(),
            z,
            rect,
            opacity,
            click_through,
            payload,
        });
        WindowResult::Ok
    }

    pub fn compose(&self, window: &str) -> WindowView {
        let mut layers = self.layers.get(window).cloned().unwrap_or_default();
        layers.sort_by(|a, b| a.z.cmp(&b.z).then_with(|| a.layer_id.cmp(&b.layer_id)));
        let top = layers.last().map(|l| l.layer_id.clone());
        WindowView {
            window: window.to_string(),
            layers,
            top,
        }
    }

    pub fn count(&self, window: &str) -> usize {
        self.layers.get(window).map(|v| v.len()).unwrap_or(0)
    }

    pub fn remove(&mut self, window: &str, layer_id: &str, provider: &str) -> bool {
        let Some(list) = self.layers.get_mut(window) else {
            return false;
        };
        let before = list.len();
        list.retain(|l| !(l.layer_id == layer_id && l.provider == provider));
        let ok = before != list.len();
        if list.is_empty() {
            self.layers.remove(window);
        }
        ok
    }

    pub fn unload(&mut self, provider: &str) -> usize {
        let mut removed = 0usize;
        for list in self.layers.values_mut() {
            let n = list.len();
            list.retain(|l| l.provider != provider);
            removed += n - list.len();
        }
        self.layers.retain(|_, v| !v.is_empty());
        removed
    }

    pub fn snapshot(&self) -> Value {
        let windows: Vec<Value> = self
            .layers
            .iter()
            .map(|(w, v)| json!({ "window": w, "layers": v.len(), "top": self.compose(w).top }))
            .collect();
        json!({ "windows": windows })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(id: &str, provider: &str, z: i32) -> WindowResult {
        let mut r = WindowOverlayRegistry::new();
        r.add(HOST_WINDOW, id, provider, z, [0, 0, 800, 600], 80, true, json!({}))
    }

    #[test]
    fn layers_compose_low_to_high_and_name_the_top() {
        let mut r = WindowOverlayRegistry::new();
        assert_eq!(r.add(HOST_WINDOW, "bottom", "p1", 10, [0, 0, 100, 100], 50, false, json!({})), WindowResult::Ok);
        assert_eq!(r.add(HOST_WINDOW, "top", "p2", 99, [10, 10, 200, 80], 100, true, json!({})), WindowResult::Ok);
        assert_eq!(r.add(HOST_WINDOW, "middle", "p1", 50, [0, 0, 10, 10], 0, true, json!({})), WindowResult::Ok);
        let v = r.compose(HOST_WINDOW);
        assert_eq!(v.layers.len(), 3);
        assert_eq!(v.layers[0].layer_id, "bottom");
        assert_eq!(v.layers[1].layer_id, "middle");
        assert_eq!(v.layers[2].layer_id, "top");
        assert_eq!(v.top, Some("top".to_string()));
        assert_eq!(r.count(HOST_WINDOW), 3);
        assert!(v.layers[2].click_through);
    }

    #[test]
    fn reserved_windows_and_bad_geometry_are_rejected() {
        let mut r = WindowOverlayRegistry::new();
        assert_eq!(r.add("core.locked.settings", "x", "p", 0, [0, 0, 1, 1], 50, true, json!({})), WindowResult::Withheld);
        assert_eq!(r.add(HOST_WINDOW, "x", "p", 0, [0, 0, 0, 1], 50, true, json!({})), WindowResult::InvalidRect);
        assert_eq!(r.add(HOST_WINDOW, "x", "p", 0, [-1, 0, 10, 10], 50, true, json!({})), WindowResult::InvalidRect);
        assert_eq!(r.add(HOST_WINDOW, "x", "p", 0, [0, 0, 10, 10], 101, true, json!({})), WindowResult::InvalidOpacity);
        assert_eq!(r.add("", "x", "p", 0, [0, 0, 10, 10], 50, true, json!({})), WindowResult::InvalidId);
    }

    #[test]
    fn duplicate_and_per_plugin_cap() {
        let mut r = WindowOverlayRegistry::new();
        assert_eq!(r.add(HOST_WINDOW, "same", "p1", 0, [0, 0, 10, 10], 50, true, json!({})), WindowResult::Ok);
        assert_eq!(r.add(HOST_WINDOW, "same", "p1", 1, [0, 0, 10, 10], 50, true, json!({})), WindowResult::Duplicate);
        for i in 1..MAX_LAYERS_PER_PLUGIN {
            assert_eq!(r.add(HOST_WINDOW, &format!("l{}", i), "p1", i as i32, [0, 0, 10, 10], 50, true, json!({})), WindowResult::Ok);
        }
        assert_eq!(r.add(HOST_WINDOW, "overflow", "p1", 99, [0, 0, 10, 10], 50, true, json!({})), WindowResult::TooMany);
        assert_eq!(r.add(HOST_WINDOW, "ok", "p2", 0, [0, 0, 10, 10], 50, true, json!({})), WindowResult::Ok);
    }

    #[test]
    fn remove_and_unload_only_touch_owned_layers() {
        let mut r = WindowOverlayRegistry::new();
        r.add(HOST_WINDOW, "a", "p1", 0, [0, 0, 10, 10], 50, true, json!({}));
        r.add(HOST_WINDOW, "b", "p2", 1, [0, 0, 10, 10], 50, true, json!({}));
        assert!(r.remove(HOST_WINDOW, "a", "p1"));
        assert_eq!(r.count(HOST_WINDOW), 1);
        assert_eq!(r.unload("p2"), 1);
        assert_eq!(r.count(HOST_WINDOW), 0);
        let s = r.snapshot();
        assert_eq!(s["windows"].as_array().map(|v| v.len()), Some(0));
    }

    #[test]
    fn single_layer_helper_is_ok() {
        assert_eq!(layer("only", "p", 0), WindowResult::Ok);
    }
}
