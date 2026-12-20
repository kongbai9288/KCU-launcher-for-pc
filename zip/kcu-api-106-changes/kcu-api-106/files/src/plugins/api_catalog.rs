//! 105: launcher API catalog (>=200 entries) and the single routing gate.
//!
//! Every API a plugin (or the owner) can touch is listed here with its layer,
//! flags and confirmation requirements. Nothing in this module performs IO,
//! reads credentials, or talks to a network: it is a pure decision surface
//! consumed by `plugins::inner_route`.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiTier { Outer, Inner, Core }

impl ApiTier {
    pub fn code(&self) -> &'static str {
        match self { ApiTier::Outer => "outer", ApiTier::Inner => "inner", ApiTier::Core => "core" }
    }
    pub fn parse(s: &str) -> Option<ApiTier> {
        match s { "outer" => Some(ApiTier::Outer), "inner" => Some(ApiTier::Inner),
                  "core" => Some(ApiTier::Core), _ => None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorTier { OuterPlugin, CertifiedInner, Owner }

impl ActorTier {
    pub fn code(&self) -> &'static str {
        match self { ActorTier::OuterPlugin => "outer_plugin",
                     ActorTier::CertifiedInner => "certified_inner", ActorTier::Owner => "owner" }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    InProcess, OwnLocalBroker, Remote, ExternalTool, Subprocess, Url,
}

impl Transport {
    pub fn parse(s: &str) -> Option<Transport> {
        match s {
            "in_process" => Some(Transport::InProcess),
            "own_local_broker" => Some(Transport::OwnLocalBroker),
            "remote" => Some(Transport::Remote),
            "external_tool" => Some(Transport::ExternalTool),
            "subprocess" => Some(Transport::Subprocess),
            "url" => Some(Transport::Url), _ => None,
        }
    }
    /// Only in-process or the launcher's own local broker are allowed. A
    /// credential must never leave this machine or be handed to a third tool.
    pub fn local_only(&self) -> bool {
        matches!(self, Transport::InProcess | Transport::OwnLocalBroker)
    }
    pub fn code(&self) -> &'static str {
        match self {
            Transport::InProcess => "in_process", Transport::OwnLocalBroker => "own_local_broker",
            Transport::Remote => "remote", Transport::ExternalTool => "external_tool",
            Transport::Subprocess => "subprocess", Transport::Url => "url",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteDecision {
    Allowed, NeedsConfirmation, DeniedUncertified, DeniedOwnerOnly,
    DeniedSelfManagement, DeniedCoreProtectedDirectRead, DeniedRemoteTransport,
    DeniedDenyAll, UnknownApi,
}

impl RouteDecision {
    pub fn code(&self) -> &'static str {
        match self {
            RouteDecision::Allowed => "allowed",
            RouteDecision::NeedsConfirmation => "needs_confirmation",
            RouteDecision::DeniedUncertified => "denied_uncertified",
            RouteDecision::DeniedOwnerOnly => "denied_owner_only",
            RouteDecision::DeniedSelfManagement => "denied_self_management",
            RouteDecision::DeniedCoreProtectedDirectRead => "denied_core_protected_direct_read",
            RouteDecision::DeniedRemoteTransport => "denied_remote_transport",
            RouteDecision::DeniedDenyAll => "denied_deny_all",
            RouteDecision::UnknownApi => "unknown_api",
        }
    }
    pub fn allowed(&self) -> bool { *self == RouteDecision::Allowed }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiSpec {
    pub id: String,
    pub domain: String,
    pub tier: ApiTier,
    pub flags: BTreeSet<String>,
}

impl ApiSpec {
    pub fn has(&self, f: &str) -> bool { self.flags.contains(f) }
    pub fn needs_confirmation(&self) -> bool {
        self.has("destructive") || self.has("confirm")
    }
}

/// (id, domain, tier, comma-separated flags). Frozen catalogue surface.
pub const API_ENTRIES: &[(&str, &str, &str, &str)] = &[
    ("launcher.boot.read_state", "launcher", "outer", "read"),
    ("launcher.boot.select_mode", "launcher", "outer", "write"),
    ("launcher.boot.shutdown", "launcher", "outer", "lifecycle,destructive,confirm"),
    ("launcher.boot.restart", "launcher", "outer", "lifecycle,destructive,confirm"),
    ("launcher.boot.check_update", "launcher", "outer", "read,network"),
    ("launcher.boot.apply_update", "launcher", "outer", "write,destructive,confirm"),
    ("launcher.boot.switch_channel", "launcher", "outer", "write,confirm"),
    ("launcher.boot.read_build_info", "launcher", "outer", "read"),
    ("launcher.boot.lock_session", "launcher", "outer", "write,confirm"),
    ("launcher.boot.unlock_session", "launcher", "outer", "write,confirm"),
    ("launcher.boot.health_probe", "launcher", "outer", "read"),
    ("launcher.boot.route_internal", "launcher", "inner", "read,certified"),
    ("instance.list", "instance", "outer", "read"),
    ("instance.create", "instance", "outer", "write,confirm"),
    ("instance.delete", "instance", "outer", "destructive,confirm"),
    ("instance.rename", "instance", "outer", "write,confirm"),
    ("instance.duplicate", "instance", "outer", "write,confirm"),
    ("instance.import", "instance", "outer", "write,confirm"),
    ("instance.export", "instance", "outer", "write,confirm"),
    ("instance.switch_active", "instance", "outer", "write"),
    ("instance.read_meta", "instance", "outer", "read"),
    ("instance.repair", "instance", "outer", "write,confirm"),
    ("instance.pin", "instance", "outer", "write"),
    ("instance.audit_state", "instance", "inner", "read,certified"),
    ("version.list", "version", "outer", "read"),
    ("version.install", "version", "outer", "write,confirm"),
    ("version.remove", "version", "outer", "destructive,confirm"),
    ("version.set_default", "version", "outer", "write"),
    ("version.resolve_loader", "version", "outer", "read"),
    ("version.check_compat", "version", "outer", "read"),
    ("version.install_fabric", "version", "outer", "write,confirm"),
    ("version.install_api", "version", "outer", "write,confirm"),
    ("version.rollback", "version", "outer", "destructive,confirm"),
    ("version.read_manifest", "version", "outer", "read"),
    ("auth.list_accounts", "auth", "outer", "read"),
    ("auth.add_account", "auth", "outer", "write,confirm"),
    ("auth.remove_account", "auth", "outer", "destructive,confirm"),
    ("auth.switch_account", "auth", "outer", "write,confirm"),
    ("auth.refresh_token", "auth", "core", "protected,localonly,audit,abstract"),
    ("auth.read_token_file", "auth", "core", "protected,localonly,audit,direct_read_denied"),
    ("auth.use_credential", "auth", "core", "protected,localonly,audit,abstract"),
    ("auth.pair_code_start", "auth", "outer", "write,confirm"),
    ("auth.pair_code_poll", "auth", "outer", "read"),
    ("auth.login_page_replace", "auth", "outer", "destructive,confirm,owner"),
    ("auth.login_page_verify", "auth", "outer", "read"),
    ("download.queue.add", "download", "outer", "write"),
    ("download.queue.pause", "download", "outer", "write"),
    ("download.queue.resume", "download", "outer", "write"),
    ("download.queue.cancel", "download", "outer", "write,confirm"),
    ("download.queue.retry", "download", "outer", "write"),
    ("download.queue.clear", "download", "outer", "destructive,confirm"),
    ("download.progress.read", "download", "outer", "read"),
    ("download.progress.aggregate", "download", "outer", "read"),
    ("download.mirror.select", "download", "outer", "write,confirm"),
    ("download.mirror.list", "download", "outer", "read"),
    ("download.history.read", "download", "outer", "read"),
    ("download.history.clear", "download", "outer", "destructive,confirm"),
    ("mod.search", "mod", "outer", "read,network"),
    ("mod.detail.read", "mod", "outer", "read,network"),
    ("mod.install", "mod", "outer", "write,confirm"),
    ("mod.uninstall", "mod", "outer", "destructive,confirm"),
    ("mod.update", "mod", "outer", "write,confirm"),
    ("mod.enable", "mod", "outer", "write"),
    ("mod.disable", "mod", "outer", "write"),
    ("mod.dependency.resolve", "mod", "outer", "read"),
    ("mod.translate.request", "mod", "outer", "model"),
    ("mod.rank.request", "mod", "outer", "model"),
    ("mod.collection.list", "mod", "outer", "read"),
    ("mod.collection.add", "mod", "outer", "write"),
    ("plugin.list", "plugin", "outer", "read"),
    ("plugin.install", "plugin", "outer", "write,confirm"),
    ("plugin.unload", "plugin", "outer", "destructive,confirm,selfdeny"),
    ("plugin.enable", "plugin", "outer", "write,selfdeny"),
    ("plugin.disable", "plugin", "outer", "write,selfdeny"),
    ("plugin.upgrade", "plugin", "outer", "write,confirm,selfdeny"),
    ("plugin.delete", "plugin", "outer", "destructive,confirm,selfdeny"),
    ("plugin.grant", "plugin", "outer", "write,confirm,selfdeny"),
    ("plugin.blacklist.add", "plugin", "outer", "write,confirm,selfdeny"),
    ("plugin.blacklist.remove", "plugin", "outer", "write,confirm,selfdeny"),
    ("plugin.alias.set", "plugin", "outer", "write,confirm,selfdeny"),
    ("plugin.self.manage", "plugin", "outer", "destructive,confirm,selfdeny,deny_all"),
    ("plugin.api.expose", "plugin", "outer", "write"),
    ("security.confirm.pending", "security", "outer", "read"),
    ("security.confirm.one", "security", "outer", "write,confirm"),
    ("security.confirm.approve_all", "security", "outer", "write,confirm,owner"),
    ("security.confirm.revoke_all", "security", "outer", "write,confirm,owner"),
    ("security.protected.list", "security", "inner", "read,certified"),
    ("security.protected.read_raw", "security", "core", "protected,localonly,audit,direct_read_denied"),
    ("security.credential.use", "security", "core", "protected,localonly,audit,abstract"),
    ("security.credential.sign", "security", "core", "protected,localonly,audit,abstract"),
    ("security.audit.read", "security", "inner", "read,certified"),
    ("security.audit.export", "security", "inner", "write,confirm,certified"),
    ("security.policy.read", "security", "outer", "read"),
    ("security.policy.set", "security", "outer", "write,confirm,owner"),
    ("route.table.read", "route", "inner", "read,certified"),
    ("route.table.resolve", "route", "inner", "read,certified"),
    ("route.tier.query", "route", "inner", "read,certified"),
    ("route.plugin.certify", "route", "outer", "write,owner,certify"),
    ("route.plugin.revoke", "route", "outer", "write,confirm,owner"),
    ("route.plugin.list_certified", "route", "inner", "read,certified"),
    ("route.outer.query", "route", "outer", "read"),
    ("route.outer.invoke", "route", "outer", "write"),
    ("route.inner.invoke", "route", "inner", "write,certified"),
    ("route.core.abstract_call", "route", "core", "protected,localonly,audit,abstract"),
    ("settings.root.read", "settings", "outer", "read"),
    ("settings.root.write", "settings", "outer", "write,confirm"),
    ("settings.group.list", "settings", "outer", "read"),
    ("settings.group.read", "settings", "outer", "read"),
    ("settings.item.set", "settings", "outer", "write,confirm"),
    ("settings.defaults.restore", "settings", "outer", "destructive,confirm"),
    ("settings.validate", "settings", "outer", "read"),
    ("settings.export", "settings", "outer", "write,confirm"),
    ("settings.import", "settings", "outer", "write,confirm"),
    ("settings.registry.read", "settings", "inner", "read,certified"),
    ("appearance.theme.list", "appearance", "outer", "read"),
    ("appearance.theme.set", "appearance", "outer", "write,confirm"),
    ("appearance.font.set", "appearance", "outer", "write,confirm"),
    ("appearance.scale.set", "appearance", "outer", "write,confirm"),
    ("appearance.accent.set", "appearance", "outer", "write,confirm"),
    ("appearance.background.set", "appearance", "outer", "write,confirm"),
    ("appearance.preview.render", "appearance", "outer", "ui"),
    ("appearance.reset", "appearance", "outer", "destructive,confirm"),
    ("appearance.assets.list", "appearance", "outer", "read"),
    ("i18n.locale.list", "i18n", "outer", "read"),
    ("i18n.locale.set", "i18n", "outer", "write,confirm"),
    ("i18n.pack.load", "i18n", "outer", "write"),
    ("i18n.pack.read", "i18n", "outer", "read"),
    ("i18n.key.resolve", "i18n", "outer", "read"),
    ("i18n.plugin.register", "i18n", "outer", "write"),
    ("i18n.fallback.trace", "i18n", "outer", "read"),
    ("i18n.missing.report", "i18n", "outer", "read"),
    ("window.overlay.add", "window", "outer", "ui"),
    ("window.overlay.remove", "window", "outer", "ui"),
    ("window.overlay.list", "window", "outer", "read"),
    ("window.overlay.zorder.set", "window", "outer", "write"),
    ("window.minimize", "window", "outer", "ui"),
    ("window.close", "window", "outer", "ui"),
    ("window.geometry.read", "window", "outer", "read"),
    ("window.resizable.set", "window", "outer", "write,confirm"),
    ("window.focus.read", "window", "outer", "read"),
    ("ui.page.route", "ui", "outer", "write"),
    ("ui.pane.list", "ui", "outer", "read"),
    ("ui.pane.open", "ui", "outer", "ui"),
    ("ui.pane.close", "ui", "outer", "ui"),
    ("ui.button.bind", "ui", "outer", "write"),
    ("ui.dialog.open", "ui", "outer", "ui"),
    ("ui.dialog.confirm", "ui", "outer", "ui,confirm"),
    ("ui.progress.render", "ui", "outer", "ui"),
    ("ui.state.snapshot", "ui", "outer", "read"),
    ("java.runtime.list", "java", "outer", "read"),
    ("java.runtime.detect", "java", "outer", "read"),
    ("java.runtime.select", "java", "outer", "write,confirm"),
    ("java.runtime.install", "java", "outer", "write,confirm"),
    ("java.runtime.remove", "java", "outer", "destructive,confirm"),
    ("java.args.set", "java", "outer", "write,confirm"),
    ("java.memory.set", "java", "outer", "write,confirm"),
    ("java.compat.check", "java", "outer", "read"),
    ("server.create", "server", "outer", "write,confirm"),
    ("server.start", "server", "outer", "lifecycle,confirm"),
    ("server.stop", "server", "outer", "lifecycle,confirm"),
    ("server.list", "server", "outer", "read"),
    ("server.port.check", "server", "outer", "read"),
    ("server.upnp.probe", "server", "outer", "read,network"),
    ("server.motd.set", "server", "outer", "write"),
    ("server.whitelist.edit", "server", "outer", "write,confirm"),
    ("server.tps.read", "server", "outer", "read"),
    ("server.log.tail", "server", "outer", "read"),
    ("world.list", "world", "outer", "read"),
    ("world.open", "world", "outer", "write"),
    ("world.delete", "world", "outer", "destructive,confirm"),
    ("world.backup", "world", "outer", "write,confirm"),
    ("world.seed.read", "world", "inner", "read,certified"),
    ("world.seed.overlay.add", "world", "outer", "write"),
    ("world.seed.overlay.view", "world", "outer", "read"),
    ("world.map.render", "world", "outer", "ui"),
    ("world.nbt.read", "world", "outer", "read"),
    ("world.explore.start", "world", "outer", "write"),
    ("skin.list", "skin", "outer", "read"),
    ("skin.preview.render", "skin", "outer", "ui"),
    ("skin.draft.create", "skin", "outer", "write"),
    ("skin.draft.save", "skin", "outer", "write"),
    ("skin.draft.delete", "skin", "outer", "destructive,confirm"),
    ("skin.draft.restore", "skin", "outer", "write,confirm"),
    ("skin.activate", "skin", "outer", "write"),
    ("skin.character.create", "skin", "outer", "write"),
    ("skin.texture.export", "skin", "outer", "write"),
    ("projection.file.list", "projection", "outer", "read"),
    ("projection.format.read", "projection", "outer", "read"),
    ("projection.decision.step", "projection", "outer", "write"),
    ("projection.scale.set", "projection", "outer", "write"),
    ("projection.view.set", "projection", "outer", "write"),
    ("projection.preview.render", "projection", "outer", "ui"),
    ("projection.workshop.open", "projection", "outer", "ui"),
    ("projection.entry.register", "projection", "outer", "write"),
    ("projection.path.validate", "projection", "outer", "read"),
    ("backup.create", "backup", "outer", "write,confirm"),
    ("backup.list", "backup", "outer", "read"),
    ("backup.restore", "backup", "outer", "write,confirm"),
    ("backup.delete", "backup", "outer", "destructive,confirm"),
    ("backup.migrate", "backup", "outer", "write,confirm"),
    ("backup.verify", "backup", "outer", "read"),
    ("backup.schedule.set", "backup", "outer", "write,confirm"),
    ("backup.snapshot.read", "backup", "outer", "read"),
    ("notice.list", "notice", "outer", "read"),
    ("notice.read", "notice", "outer", "read"),
    ("notice.dismiss", "notice", "outer", "write"),
    ("notice.sponsor.open", "notice", "outer", "ui,network"),
    ("notice.publish", "notice", "outer", "write,confirm,owner"),
    ("notice.subscribe", "notice", "outer", "write"),
    ("notice.center.open", "notice", "outer", "ui"),
    ("notice.history.clear", "notice", "outer", "destructive,confirm"),
    ("diagnostics.log.read", "diagnostics", "inner", "read,certified"),
    ("diagnostics.log.tail", "diagnostics", "outer", "read"),
    ("diagnostics.audit.read", "diagnostics", "inner", "read,certified"),
    ("diagnostics.audit.watch", "diagnostics", "inner", "write,certified"),
    ("diagnostics.report.generate", "diagnostics", "outer", "write"),
    ("diagnostics.report.export", "diagnostics", "outer", "write,confirm"),
    ("diagnostics.diag_line.emit", "diagnostics", "outer", "read"),
    ("diagnostics.health.read", "diagnostics", "outer", "read"),
    ("diagnostics.crash.report", "diagnostics", "outer", "write,confirm"),
    ("model.translate.invoke", "model", "outer", "model"),
    ("model.rank.invoke", "model", "outer", "model"),
    ("model.slot.list", "model", "outer", "read"),
    ("model.slot.register", "model", "outer", "write,confirm"),
    ("model.provider.bind", "model", "inner", "write,confirm,certified"),
    ("model.phase.read", "model", "outer", "read"),
    ("model.pending.read", "model", "outer", "read"),
    ("model.fallback.run", "model", "outer", "model"),
    ("network.mirror.list", "network", "outer", "read"),
    ("network.mirror.set", "network", "outer", "write,confirm"),
    ("network.region.detect", "network", "outer", "read,network"),
    ("network.request.send", "network", "outer", "write,network,confirm"),
    ("network.endpoint.read", "network", "inner", "read,certified"),
    ("network.endpoint.set", "network", "outer", "write,confirm,owner"),
    ("network.doh.toggle", "network", "outer", "write,confirm"),
    ("network.lan.discover", "network", "outer", "write,network"),
    ("network.lan.pair", "network", "outer", "write,network,confirm"),
    ("network.proxy.set", "network", "outer", "write,confirm"),
    ("installer.page.read", "installer", "outer", "read"),
    ("installer.component.list", "installer", "outer", "read"),
    ("installer.component.toggle", "installer", "outer", "write"),
    ("installer.dir.set", "installer", "outer", "write,confirm"),
    ("installer.dir.validate", "installer", "outer", "read"),
    ("installer.progress.read", "installer", "outer", "read"),
    ("installer.progress.render", "installer", "outer", "ui"),
    ("installer.start", "installer", "outer", "write,confirm"),
    ("installer.rollback", "installer", "outer", "destructive,confirm"),
    ("cli.command.list", "cli", "outer", "read"),
    ("cli.command.run", "cli", "outer", "write"),
    ("cli.command.delete", "cli", "outer", "destructive,confirm"),
    ("cli.command.restrict", "cli", "outer", "write,confirm,owner"),
    ("cli.session.read", "cli", "outer", "read"),
    ("cli.history.read", "cli", "outer", "read"),
    ("cli.history.clear", "cli", "outer", "destructive,confirm"),
    ("cli.output.capture", "cli", "outer", "read"),
    ("storage.cache.read", "storage", "outer", "read"),
    ("storage.cache.clear", "storage", "outer", "destructive,confirm"),
    ("storage.file.list", "storage", "outer", "read"),
    ("storage.file.read", "storage", "outer", "read"),
    ("storage.file.write", "storage", "outer", "write,confirm"),
    ("storage.file.delete", "storage", "outer", "destructive,confirm"),
    ("storage.path.validate", "storage", "outer", "read"),
    ("storage.protected.read", "storage", "core", "protected,localonly,audit,direct_read_denied"),
    ("lifecycle.plugin.load", "lifecycle", "outer", "write,selfdeny"),
    ("lifecycle.plugin.unload", "lifecycle", "outer", "write,selfdeny"),
    ("lifecycle.host.shutdown", "lifecycle", "outer", "lifecycle,destructive,confirm,owner"),
    ("lifecycle.host.restart", "lifecycle", "outer", "lifecycle,destructive,confirm,owner"),
    ("lifecycle.deps.resolve", "lifecycle", "outer", "read"),
    ("lifecycle.ready.check", "lifecycle", "outer", "read"),
    ("lifecycle.state.dump", "lifecycle", "inner", "read,certified"),
    ("lifecycle.self.manage", "lifecycle", "outer", "destructive,confirm,selfdeny,deny_all"),
    // 106: coverage for launcher modules that had no API surface yet.
    ("firstrun.state.read", "firstrun", "outer", "read"),
    ("firstrun.step.add", "firstrun", "outer", "write,confirm"),
    ("firstrun.step.remove", "firstrun", "outer", "write,confirm"),
    ("firstrun.step.advance", "firstrun", "outer", "write"),
    ("firstrun.step.back", "firstrun", "outer", "write"),
    ("firstrun.step.skip", "firstrun", "outer", "write,confirm"),
    ("firstrun.finish", "firstrun", "outer", "write,confirm"),
    ("firstrun.reset", "firstrun", "outer", "destructive,confirm"),
    ("popup.registry.list", "popup", "outer", "read"),
    ("popup.open", "popup", "outer", "ui"),
    ("popup.open_all", "popup", "outer", "ui"),
    ("popup.close", "popup", "outer", "ui"),
    ("popup.close_all", "popup", "outer", "ui"),
    ("popup.force_close_all", "popup", "outer", "destructive,confirm"),
    ("popup.state.read", "popup", "outer", "read"),
    ("popup.audit.read", "popup", "inner", "read,certified"),
    ("search.query", "search", "outer", "read"),
    ("search.filter.add", "search", "outer", "write"),
    ("search.filter.remove", "search", "outer", "write,confirm"),
    ("search.filter.toggle", "search", "outer", "write"),
    ("search.exclude.edit", "search", "outer", "write"),
    ("search.history.read", "search", "outer", "read"),
    ("search.history.clear", "search", "outer", "destructive,confirm"),
    ("search.scope.set", "search", "outer", "write"),
    ("widget.layout.read", "widget", "outer", "read"),
    ("widget.slot.add", "widget", "outer", "write"),
    ("widget.slot.remove", "widget", "outer", "write,confirm"),
    ("widget.slot.move", "widget", "outer", "write"),
    ("widget.slot.pin", "widget", "outer", "write"),
    ("widget.mode.set", "widget", "outer", "write,confirm"),
    ("widget.layout.reset", "widget", "outer", "destructive,confirm"),
    ("widget.layout.snapshot", "widget", "inner", "read,certified"),
    ("studio.entry.list", "studio", "outer", "read"),
    ("studio.entry.add", "studio", "outer", "write"),
    ("studio.entry.remove", "studio", "outer", "destructive,confirm"),
    ("studio.format.set", "studio", "outer", "write"),
    ("studio.target_px.set", "studio", "outer", "write"),
    ("studio.fit.set", "studio", "outer", "write"),
    ("studio.entry.export", "studio", "outer", "write"),
    ("studio.preset.apply", "studio", "outer", "write,confirm"),
    ("consent.state.read", "consent", "outer", "read"),
    ("consent.check", "consent", "outer", "read"),
    ("consent.grant", "consent", "outer", "write,confirm,owner"),
    ("consent.decline", "consent", "outer", "write,confirm,owner"),
    ("consent.revoke_all", "consent", "outer", "destructive,confirm,owner"),
    ("consent.policy.read", "consent", "outer", "read"),
    ("consent.popup.require", "consent", "outer", "write"),
    ("consent.audit.read", "consent", "inner", "read,certified"),
    ("region.status.read", "region", "outer", "read"),
    ("region.detect", "region", "outer", "read,network"),
    ("region.evaluate", "region", "outer", "read"),
    ("region.policy.read", "region", "outer", "read"),
    ("region.offline.check", "region", "outer", "read"),
    ("region.diagnostic.read", "region", "inner", "read,certified"),
    ("region.cache.refresh", "region", "outer", "write"),
    ("region.override.set", "region", "outer", "write,confirm,owner"),
    ("generator.session.list", "generator", "outer", "read"),
    ("generator.session.create", "generator", "outer", "write"),
    ("generator.session.remove", "generator", "outer", "destructive,confirm"),
    ("generator.session.input.set", "generator", "outer", "write"),
    ("generator.session.run", "generator", "outer", "write,model"),
    ("generator.translation.add", "generator", "outer", "write"),
    ("generator.translation.remove", "generator", "outer", "write,confirm"),
    ("generator.history.clear", "generator", "outer", "destructive,confirm"),
    ("integrity.verify", "integrity", "outer", "read"),
    ("integrity.baseline.read", "integrity", "outer", "read"),
    ("integrity.baseline.set", "integrity", "outer", "write,confirm,owner"),
    ("integrity.signature.verify", "integrity", "outer", "read"),
    ("integrity.drift.report", "integrity", "outer", "read"),
    ("integrity.selfcheck.run", "integrity", "outer", "write"),
    ("integrity.policy.read", "integrity", "outer", "read"),
    ("integrity.audit.read", "integrity", "inner", "read,certified"),
    ("stats.totals.read", "stats", "outer", "read"),
    ("stats.session.start", "stats", "outer", "write"),
    ("stats.session.end", "stats", "outer", "write"),
    ("stats.session.list", "stats", "outer", "read"),
    ("stats.trend.read", "stats", "outer", "read"),
    ("stats.export", "stats", "outer", "write,confirm"),
    ("stats.reset", "stats", "outer", "destructive,confirm"),
    ("stats.aggregate.read", "stats", "inner", "read,certified"),
    ("extension.slot.list", "extension", "outer", "read"),
    ("extension.slot.state", "extension", "outer", "read"),
    ("extension.install.begin", "extension", "outer", "write,confirm"),
    ("extension.install.accept", "extension", "outer", "write,confirm"),
    ("extension.gate.query", "extension", "outer", "read"),
    ("extension.gate.evaluate", "extension", "outer", "read"),
    ("extension.auto_disable.read", "extension", "outer", "read"),
    ("extension.policy.read", "extension", "outer", "read"),
    ("launch.progress.read", "launch", "outer", "read"),
    ("launch.phase.advance", "launch", "outer", "write"),
    ("launch.cancel", "launch", "outer", "write,confirm"),
    ("launch.fail", "launch", "outer", "write"),
    ("launch.sequence.read", "launch", "outer", "read"),
    ("launch.state.snapshot", "launch", "outer", "read"),
    ("launch.timeline.read", "launch", "inner", "read,certified"),
    ("launch.progress.reset", "launch", "outer", "destructive,confirm"),
];
pub const MIN_API_COUNT: usize = 200;
pub const CATALOG_DOMAIN_COUNT: usize = 28;

pub fn all_apis() -> Vec<ApiSpec> {
    API_ENTRIES.iter().map(|(id, domain, tier, flags)| ApiSpec {
        id: (*id).to_string(),
        domain: (*domain).to_string(),
        tier: ApiTier::parse(tier).unwrap_or(ApiTier::Outer),
        flags: flags.split(',').map(|s| s.to_string()).collect(),
    }).collect()
}

pub fn spec(id: &str) -> Option<ApiSpec> {
    all_apis().into_iter().find(|s| s.id == id)
}

pub fn by_domain(domain: &str) -> Vec<ApiSpec> {
    all_apis().into_iter().filter(|s| s.domain == domain).collect()
}

pub fn by_tier(tier: ApiTier) -> Vec<ApiSpec> {
    all_apis().into_iter().filter(|s| s.tier == tier).collect()
}

pub fn domains() -> Vec<String> {
    let mut m = BTreeSet::new();
    for s in all_apis() { m.insert(s.domain); }
    m.into_iter().collect()
}

pub fn count() -> usize { API_ENTRIES.len() }

pub fn summary() -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for s in all_apis() {
        *m.entry(format!("tier.{}", s.tier.code())).or_insert(0) += 1;
        *m.entry(format!("domain.{}", s.domain)).or_insert(0) += 1;
        if s.needs_confirmation() { *m.entry("needs_confirmation".to_string()).or_insert(0) += 1; }
        if s.has("selfdeny") { *m.entry("self_deny".to_string()).or_insert(0) += 1; }
        if s.has("direct_read_denied") { *m.entry("direct_read_denied".to_string()).or_insert(0) += 1; }
        if s.has("owner") { *m.entry("owner_only".to_string()).or_insert(0) += 1; }
        if s.has("certified") { *m.entry("certified_only".to_string()).or_insert(0) += 1; }
    }
    m
}

/// Fail-closed static validation of the catalogue itself.
pub fn validate_apis() -> Result<(), String> {
    let all = all_apis();
    if all.len() < MIN_API_COUNT { return Err("catalog_too_small".to_string()); }
    let mut ids = BTreeSet::new();
    let mut per_domain: BTreeMap<String, usize> = BTreeMap::new();
    for s in &all {
        if !ids.insert(s.id.clone()) { return Err(format!("duplicate_id:{}", s.id)); }
        if s.id.split('.').next() != Some(s.domain.as_str()) {
            return Err(format!("domain_mismatch:{}", s.id));
        }
        *per_domain.entry(s.domain.clone()).or_insert(0) += 1;
        if s.tier == ApiTier::Core {
            for f in ["protected", "localonly", "audit"] {
                if !s.has(f) { return Err(format!("core_missing_{}:{}", f, s.id)); }
            }
            if !s.has("abstract") && !s.has("direct_read_denied") {
                return Err(format!("core_not_abstract:{}", s.id));
            }
        }
        if s.tier == ApiTier::Inner && !s.has("certified") {
            return Err(format!("inner_not_certified:{}", s.id));
        }
        if s.has("destructive") && !s.has("confirm") {
            return Err(format!("destructive_without_confirm:{}", s.id));
        }
        if s.has("certify") && !s.has("owner") {
            return Err(format!("certify_not_owner:{}", s.id));
        }
    }
    if per_domain.len() < 20 { return Err("too_few_domains".to_string()); }
    for (d, n) in per_domain {
        if n < 8 { return Err(format!("domain_too_small:{}:{}", d, n)); }
    }
    Ok(())
}

/// One gate for every API. Order matters: hard prohibitions first, then
/// transport locality, then owner/certification, then confirmation.
pub fn route(
    s: &ApiSpec,
    actor: ActorTier,
    confirmed: bool,
    transport: Transport,
    actor_id: &str,
    target_id: &str,
    alias_target: Option<&str>,
    behalf_tail: Option<&str>,
) -> RouteDecision {
    if s.has("deny_all") { return RouteDecision::DeniedDenyAll; }
    if s.has("direct_read_denied") {
        return RouteDecision::DeniedCoreProtectedDirectRead;
    }
    if s.has("selfdeny") {
        let same = target_id == actor_id
            || alias_target == Some(actor_id)
            || behalf_tail == Some(actor_id);
        if same { return RouteDecision::DeniedSelfManagement; }
    }
    if s.tier == ApiTier::Core && !s.has("abstract") {
        return RouteDecision::DeniedCoreProtectedDirectRead;
    }
    if s.has("localonly") && !transport.local_only() {
        return RouteDecision::DeniedRemoteTransport;
    }
    if s.has("owner") && actor != ActorTier::Owner {
        return RouteDecision::DeniedOwnerOnly;
    }
    if (s.tier == ApiTier::Inner || s.has("certified"))
        && actor == ActorTier::OuterPlugin {
        return RouteDecision::DeniedUncertified;
    }
    if s.has("certify") && actor != ActorTier::Owner {
        return RouteDecision::DeniedUncertified;
    }
    if s.needs_confirmation() && !confirmed {
        return RouteDecision::NeedsConfirmation;
    }
    RouteDecision::Allowed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_at_least_200_unique_apis_over_20_domains() {
        assert!(count() >= MIN_API_COUNT, "count={}", count());
        assert!(domains().len() >= 20);
        assert_eq!(validate_apis(), Ok(()));
        let ids: BTreeSet<&str> = API_ENTRIES.iter().map(|e| e.0).collect();
        assert_eq!(ids.len(), API_ENTRIES.len());
    }

    #[test]
    fn three_tiers_are_all_populated() {
        assert!(!by_tier(ApiTier::Outer).is_empty());
        assert!(!by_tier(ApiTier::Inner).is_empty());
        assert!(!by_tier(ApiTier::Core).is_empty());
        assert!(by_tier(ApiTier::Outer).len() > by_tier(ApiTier::Inner).len());
    }

    #[test]
    fn every_destructive_api_requires_confirmation() {
        for s in all_apis() {
            if s.has("destructive") {
                assert!(s.has("confirm"), "{}", s.id);
                assert!(s.needs_confirmation());
            }
        }
    }

    #[test]
    fn token_file_direct_read_is_permanently_denied() {
        let s = spec("auth.read_token_file").unwrap();
        assert_eq!(s.tier, ApiTier::Core);
        assert!(s.has("direct_read_denied"));
        assert_eq!(
            route(&s, ActorTier::Owner, true, Transport::InProcess,
                  "owner", "auth", None, None),
            RouteDecision::DeniedCoreProtectedDirectRead
        );
        let st = spec("storage.protected.read").unwrap();
        assert_eq!(
            route(&st, ActorTier::CertifiedInner, true, Transport::InProcess,
                  "p1", "file", None, None),
            RouteDecision::DeniedCoreProtectedDirectRead
        );
    }

    #[test]
    fn credential_use_is_abstract_local_and_audited() {
        let s = spec("auth.use_credential").unwrap();
        assert!(s.has("abstract") && s.has("localonly") && s.has("audit"));
        assert_eq!(
            route(&s, ActorTier::OuterPlugin, false, Transport::InProcess,
                  "p1", "cred", None, None),
            RouteDecision::Allowed
        );
        for t in [Transport::Remote, Transport::ExternalTool,
                  Transport::Subprocess, Transport::Url] {
            assert_eq!(
                route(&s, ActorTier::Owner, true, t, "owner", "cred", None, None),
                RouteDecision::DeniedRemoteTransport
            );
        }
        assert!(Transport::InProcess.local_only());
        assert!(Transport::OwnLocalBroker.local_only());
        assert!(!Transport::Remote.local_only());
    }

    #[test]
    fn a_plugin_cannot_manage_itself_even_via_alias_or_delegate() {
        let s = spec("plugin.unload").unwrap();
        let direct = route(&s, ActorTier::OuterPlugin, true, Transport::InProcess,
                           "p1", "p1", None, None);
        assert_eq!(direct, RouteDecision::DeniedSelfManagement);
        let via_alias = route(&s, ActorTier::OuterPlugin, true, Transport::InProcess,
                              "p1", "p2", Some("p1"), None);
        assert_eq!(via_alias, RouteDecision::DeniedSelfManagement);
        let via_delegate = route(&s, ActorTier::Owner, true, Transport::InProcess,
                                 "owner", "p2", None, Some("p1"));
        // owner acting on p2 is fine; the delegate tail must match the actor
        assert_ne!(via_delegate, RouteDecision::DeniedSelfManagement);
        let blocked = route(&s, ActorTier::OuterPlugin, true, Transport::InProcess,
                            "p1", "p2", None, Some("p1"));
        assert_eq!(blocked, RouteDecision::DeniedSelfManagement);
        let deny = spec("plugin.self.manage").unwrap();
        assert_eq!(
            route(&deny, ActorTier::Owner, true, Transport::InProcess,
                  "owner", "p1", None, None),
            RouteDecision::DeniedDenyAll
        );
    }

    #[test]
    fn inner_apis_require_certified_plugin_or_owner() {
        let s = spec("route.table.read").unwrap();
        assert_eq!(s.tier, ApiTier::Inner);
        assert_eq!(
            route(&s, ActorTier::OuterPlugin, false, Transport::InProcess,
                  "p1", "route", None, None),
            RouteDecision::DeniedUncertified
        );
        assert_eq!(
            route(&s, ActorTier::CertifiedInner, false, Transport::InProcess,
                  "p1", "route", None, None),
            RouteDecision::Allowed
        );
        assert_eq!(
            route(&s, ActorTier::Owner, false, Transport::InProcess,
                  "owner", "route", None, None),
            RouteDecision::Allowed
        );
    }

    #[test]
    fn owner_only_and_certify_apis_refuse_plugins() {
        let s = spec("route.plugin.certify").unwrap();
        assert!(s.has("owner") && s.has("certify"));
        assert_eq!(
            route(&s, ActorTier::CertifiedInner, true, Transport::InProcess,
                  "p1", "p2", None, None),
            RouteDecision::DeniedOwnerOnly
        );
        assert_eq!(
            route(&s, ActorTier::Owner, true, Transport::InProcess,
                  "owner", "p2", None, None),
            RouteDecision::Allowed
        );
    }

    #[test]
    fn delete_and_destructive_ops_wait_for_confirmation() {
        let s = spec("cli.command.delete").unwrap();
        assert!(s.has("destructive"));
        assert_eq!(
            route(&s, ActorTier::Owner, false, Transport::InProcess,
                  "owner", "cmd", None, None),
            RouteDecision::NeedsConfirmation
        );
        assert_eq!(
            route(&s, ActorTier::Owner, true, Transport::InProcess,
                  "owner", "cmd", None, None),
            RouteDecision::Allowed
        );
    }

    #[test]
    fn outer_apis_stay_open_by_default() {
        let s = spec("download.progress.read").unwrap();
        assert_eq!(
            route(&s, ActorTier::OuterPlugin, false, Transport::InProcess,
                  "p1", "download", None, None),
            RouteDecision::Allowed
        );
        assert_eq!(spec("does.not.exist"), None);
    }

    #[test]
    fn summary_counts_are_consistent_with_the_all_apis() {
        let m = summary();
        assert_eq!(m["tier.outer"] + m["tier.inner"] + m["tier.core"], count());
        assert!(m["needs_confirmation"] > 20);
        assert!(m["self_deny"] > 5);
        assert!(m["direct_read_denied"] >= 3);
        assert!(m["certified_only"] > 10);
        assert!(m["owner_only"] > 3);
        assert_eq!(by_domain("plugin").len(), 13);
    }

    #[test]
    fn transport_parse_and_codes_round_trip() {
        for (c, t) in [("in_process", Transport::InProcess),
                       ("own_local_broker", Transport::OwnLocalBroker),
                       ("remote", Transport::Remote),
                       ("external_tool", Transport::ExternalTool),
                       ("subprocess", Transport::Subprocess),
                       ("url", Transport::Url)] {
            assert_eq!(Transport::parse(c), Some(t));
            assert_eq!(t.code(), c);
        }
        assert_eq!(Transport::parse("carrier_pigeon"), None);
    }
}

