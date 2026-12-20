//! 106: contract metadata for every API in `api_catalog`.
//!
//! The catalogue answers "may this actor call this API under which rules";
//! this module answers "what does the API take and return". One doc row per
//! catalogue id, checked both ways by `validate_docs()` so a new API without a
//! contract or a stale contract without an API fails closed at startup.
use crate::plugins::api_catalog::{spec, ApiTier};
use serde_json::{json, Value};

pub const API_DOC_VERSION: &str = "1.0.0";
pub const STABILITY_STABLE: &str = "stable";
pub const STABILITY_BETA: &str = "beta";
pub const STABILITY_INTERNAL: &str = "internal";

/// (id, summary, params, returns). Stability is derived from the API tier:
/// outer = stable, inner = beta (owner-certified), core = internal (abstract).
pub const API_DOCS: &[(&str, &str, &str, &str)] = &[
    ("launcher.boot.read_state", "Read current launcher boot state", "none", "object{state, mode}"),
    ("launcher.boot.select_mode", "Select launcher boot mode", "mode:string", "object{mode}"),
    ("launcher.boot.shutdown", "Shut the launcher down", "target:string", "object{shutdown}"),
    ("launcher.boot.restart", "Restart the launcher", "target:string", "object{restart}"),
    ("launcher.boot.check_update", "Check for a launcher update", "channel?:string", "object{available, version}"),
    ("launcher.boot.apply_update", "Apply a downloaded launcher update", "version:string", "object{applied}"),
    ("launcher.boot.switch_channel", "Switch the update channel", "channel:string", "object{channel}"),
    ("launcher.boot.read_build_info", "Read build and API version info", "none", "object{name, version, api_version}"),
    ("launcher.boot.lock_session", "Lock the launcher session", "target:string", "object{locked}"),
    ("launcher.boot.unlock_session", "Unlock the launcher session", "target:string", "object{locked}"),
    ("launcher.boot.health_probe", "Probe launcher health and catalog validity", "none", "object{healthy, apis}"),
    ("launcher.boot.route_internal", "Read the internal boot route table", "none", "object{routes}"),
    ("instance.list", "List game instances", "none", "array{instance}"),
    ("instance.create", "Create a game instance", "name:string, version:string", "object{id}"),
    ("instance.delete", "Delete a game instance", "target:string", "object{deleted}"),
    ("instance.rename", "Rename a game instance", "target:string, name:string", "object{id, name}"),
    ("instance.duplicate", "Duplicate a game instance", "target:string, name:string", "object{id}"),
    ("instance.import", "Import a game instance archive", "target:string, path:string", "object{id}"),
    ("instance.export", "Export a game instance archive", "target:string, path:string", "object{path}"),
    ("instance.switch_active", "Switch the active instance", "target:string", "object{active}"),
    ("instance.read_meta", "Read instance metadata", "target:string", "object{meta}"),
    ("instance.repair", "Repair an instance installation", "target:string", "object{repaired}"),
    ("instance.pin", "Pin or unpin an instance", "target:string, pinned:bool", "object{pinned}"),
    ("instance.audit_state", "Read the internal instance audit state", "none", "object{instances}"),
    ("version.list", "List available game versions", "none", "array{version}"),
    ("version.install", "Install a game version", "version:string, loader?:string", "object{installed}"),
    ("version.remove", "Remove an installed version", "target:string", "object{removed}"),
    ("version.set_default", "Set the default game version", "version:string", "object{default}"),
    ("version.resolve_loader", "Resolve a loader for a version", "version:string, loader:string", "object{loader}"),
    ("version.check_compat", "Check version and loader compatibility", "version:string, loader:string", "object{compatible}"),
    ("version.install_fabric", "Install the Fabric loader", "version:string, loader_version:string", "object{installed}"),
    ("version.install_api", "Install a modding API layer", "version:string, api:string", "object{installed}"),
    ("version.rollback", "Roll back to a previous version", "target:string, version:string", "object{rolled_back}"),
    ("version.read_manifest", "Read a version manifest", "target:string", "object{manifest}"),
    ("auth.list_accounts", "List stored accounts", "none", "array{account}"),
    ("auth.add_account", "Add an account", "type:string, label:string", "object{id}"),
    ("auth.remove_account", "Remove an account", "target:string", "object{removed}"),
    ("auth.switch_account", "Switch the active account", "target:string", "object{active}"),
    ("auth.refresh_token", "Refresh the stored credential through the host", "scope:string", "object{performed, token}"),
    ("auth.read_token_file", "Direct token file read (permanently denied)", "target:string", "never"),
    ("auth.use_credential", "Use a credential abstractly inside the host", "scope:string, operation:string", "object{performed, token}"),
    ("auth.pair_code_start", "Start a device pair-code login", "none", "object{code, expires}"),
    ("auth.pair_code_poll", "Poll a device pair-code login", "code:string", "object{status}"),
    ("auth.login_page_replace", "Replace the built-in login page", "target:string, digest:string", "object{replaced}"),
    ("auth.login_page_verify", "Verify the built-in login page digest", "none", "object{valid}"),
    ("download.queue.add", "Add a download task to the queue", "target:string, url_ref:string", "object{task_id}"),
    ("download.queue.pause", "Pause a download task", "target:string", "object{paused}"),
    ("download.queue.resume", "Resume a download task", "target:string", "object{resumed}"),
    ("download.queue.cancel", "Cancel a download task", "target:string", "object{cancelled}"),
    ("download.queue.retry", "Retry a failed download task", "target:string", "object{retried}"),
    ("download.queue.clear", "Clear finished download tasks", "none", "object{cleared}"),
    ("download.progress.read", "Read one download task progress", "target:string", "object{percent, state}"),
    ("download.progress.aggregate", "Read aggregate download progress", "none", "object{percent, active}"),
    ("download.mirror.select", "Select the active download mirror", "mirror:string", "object{mirror}"),
    ("download.mirror.list", "List download mirrors", "none", "array{mirror}"),
    ("download.history.read", "Read download history", "none", "array{entry}"),
    ("download.history.clear", "Clear download history", "none", "object{cleared}"),
    ("mod.search", "Search mods in the configured sources", "query:string, source?:string", "array{mod}"),
    ("mod.detail.read", "Read mod details", "target:string", "object{mod}"),
    ("mod.install", "Install a mod into an instance", "target:string, instance:string", "object{installed}"),
    ("mod.uninstall", "Uninstall a mod from an instance", "target:string, instance:string", "object{removed}"),
    ("mod.update", "Update an installed mod", "target:string, instance:string", "object{updated}"),
    ("mod.enable", "Enable an installed mod", "target:string, instance:string", "object{enabled}"),
    ("mod.disable", "Disable an installed mod", "target:string, instance:string", "object{disabled}"),
    ("mod.dependency.resolve", "Resolve mod dependencies", "target:string", "object{dependencies}"),
    ("mod.translate.request", "Request mod translation through a model slot", "target:string, locale:string", "object{pending}"),
    ("mod.rank.request", "Request mod ranking through a model slot", "target:string, query:string", "object{pending}"),
    ("mod.collection.list", "List mod collections", "none", "array{collection}"),
    ("mod.collection.add", "Add a mod to a collection", "target:string, collection:string", "object{added}"),
    ("plugin.list", "List installed plugins", "none", "array{plugin}"),
    ("plugin.install", "Install a plugin package", "target:string, path:string", "object{installed}"),
    ("plugin.unload", "Unload a plugin (self-management denied)", "target:string", "object{unloaded}"),
    ("plugin.enable", "Enable a plugin (self-management denied)", "target:string", "object{enabled}"),
    ("plugin.disable", "Disable a plugin (self-management denied)", "target:string", "object{disabled}"),
    ("plugin.upgrade", "Upgrade a plugin (self-management denied)", "target:string, version?:string", "object{upgraded}"),
    ("plugin.delete", "Delete a plugin (self-management denied)", "target:string", "object{deleted}"),
    ("plugin.grant", "Grant a capability to a plugin (self-management denied)", "target:string, capability:string", "object{granted}"),
    ("plugin.blacklist.add", "Blacklist a plugin (self-management denied)", "target:string", "object{blacklisted}"),
    ("plugin.blacklist.remove", "Remove a plugin from the blacklist (self-management denied)", "target:string", "object{unlisted}"),
    ("plugin.alias.set", "Set a plugin alias (self-management denied)", "target:string, alias:string", "object{alias}"),
    ("plugin.self.manage", "Plugin self-management (always denied)", "target:string", "never"),
    ("plugin.api.expose", "Expose a plugin API", "name:string, version:string", "object{id}"),
    ("security.confirm.pending", "List confirmations waiting for the owner", "none", "object{count, pending}"),
    ("security.confirm.one", "Confirm one pending operation as owner", "api:string, target:string", "object{confirmed}"),
    ("security.confirm.approve_all", "Approve every pending confirmation for this session", "none", "object{granted}"),
    ("security.confirm.revoke_all", "Revoke session-wide confirmation approval", "none", "object{revoked}"),
    ("security.protected.list", "List protected core resources", "none", "array{resource}"),
    ("security.protected.read_raw", "Direct protected raw read (permanently denied)", "target:string", "never"),
    ("security.credential.use", "Use a protected credential abstractly", "scope:string, operation:string", "object{performed, token}"),
    ("security.credential.sign", "Sign with a protected credential abstractly", "scope:string, operation:string", "object{performed, token}"),
    ("security.audit.read", "Read the security audit trail", "none", "object{lines}"),
    ("security.audit.export", "Export the security audit trail", "path:string", "object{exported}"),
    ("security.policy.read", "Read the active security policy", "none", "object{policy}"),
    ("security.policy.set", "Set the security policy as owner", "policy:object", "object{policy}"),
    ("route.table.read", "Read the full API routing table", "none", "object{apis}"),
    ("route.table.resolve", "Resolve one API routing entry", "api:string", "object{entry}"),
    ("route.tier.query", "Query the tier of an API", "api:string", "object{tier}"),
    ("route.plugin.certify", "Certify a plugin for the inner layer as owner", "plugin:string", "object{certified}"),
    ("route.plugin.revoke", "Revoke a plugin inner certification as owner", "plugin:string", "object{revoked}"),
    ("route.plugin.list_certified", "List owner-certified inner plugins", "none", "array{plugin}"),
    ("route.outer.query", "Query whether an outer API is reachable", "api:string", "object{reachable}"),
    ("route.outer.invoke", "Invoke an API through the outer route", "api:string, target:string", "object{result}"),
    ("route.inner.invoke", "Invoke an API through the inner route", "api:string, target:string", "object{result}"),
    ("route.core.abstract_call", "Call a core abstraction locally", "scope:string, operation:string", "object{performed, token}"),
    ("settings.root.read", "Read the settings root", "none", "object{settings}"),
    ("settings.root.write", "Replace the settings root", "settings:object", "object{written}"),
    ("settings.group.list", "List settings groups", "none", "array{group}"),
    ("settings.group.read", "Read one settings group", "group:string", "object{group}"),
    ("settings.item.set", "Set one settings item", "key:string, value:any", "object{key, value}"),
    ("settings.defaults.restore", "Restore default settings", "none", "object{restored}"),
    ("settings.validate", "Validate a settings payload", "settings:object", "object{valid}"),
    ("settings.export", "Export settings to a payload", "none", "object{payload}"),
    ("settings.import", "Import settings from a payload", "payload:object", "object{imported}"),
    ("settings.registry.read", "Read the internal settings registry", "none", "object{registry}"),
    ("appearance.theme.list", "List available themes", "none", "array{theme}"),
    ("appearance.theme.set", "Select the active theme", "theme:string", "object{theme}"),
    ("appearance.font.set", "Set the UI font", "font:string", "object{font}"),
    ("appearance.scale.set", "Set the UI scale", "scale:number", "object{scale}"),
    ("appearance.accent.set", "Set the accent color", "color:string", "object{accent}"),
    ("appearance.background.set", "Set the background asset", "asset:string", "object{background}"),
    ("appearance.preview.render", "Render an appearance preview", "theme?:string", "object{preview}"),
    ("appearance.reset", "Reset appearance overrides", "none", "object{reset}"),
    ("appearance.assets.list", "List appearance assets", "none", "array{asset}"),
    ("i18n.locale.list", "List available locales", "none", "array{locale}"),
    ("i18n.locale.set", "Set the active locale", "locale:string", "object{locale}"),
    ("i18n.pack.load", "Load a language pack", "locale:string", "object{loaded}"),
    ("i18n.pack.read", "Read a loaded language pack", "locale:string", "object{pack}"),
    ("i18n.key.resolve", "Resolve one translation key", "key:string, locale?:string", "object{text}"),
    ("i18n.plugin.register", "Register plugin translations", "plugin:string, pack:object", "object{registered}"),
    ("i18n.fallback.trace", "Trace a translation fallback chain", "key:string", "object{chain}"),
    ("i18n.missing.report", "Report missing translation keys", "locale?:string", "array{key}"),
    ("window.overlay.add", "Add a window overlay layer", "id:string, rect:array", "object{added}"),
    ("window.overlay.remove", "Remove a window overlay layer", "id:string", "object{removed}"),
    ("window.overlay.list", "List window overlay layers", "none", "array{layer}"),
    ("window.overlay.zorder.set", "Set overlay z-order", "id:string, z:number", "object{z}"),
    ("window.minimize", "Minimize the launcher window", "none", "object{minimized}"),
    ("window.close", "Close the launcher window", "none", "object{closed}"),
    ("window.geometry.read", "Read window geometry", "none", "object{geometry}"),
    ("window.resizable.set", "Set whether the window is resizable", "resizable:bool", "object{resizable}"),
    ("window.focus.read", "Read window focus state", "none", "object{focused}"),
    ("ui.page.route", "Navigate to a UI page", "page:string", "object{page}"),
    ("ui.pane.list", "List UI panes", "none", "array{pane}"),
    ("ui.pane.open", "Open a UI pane", "pane:string", "object{open}"),
    ("ui.pane.close", "Close a UI pane", "pane:string", "object{closed}"),
    ("ui.button.bind", "Bind a button action", "button:string, action:string", "object{bound}"),
    ("ui.dialog.open", "Open a dialog", "dialog:string", "object{open}"),
    ("ui.dialog.confirm", "Open a confirmation dialog", "dialog:string, message:string", "object{confirmed}"),
    ("ui.progress.render", "Render a progress indicator", "value:number", "object{rendered}"),
    ("ui.state.snapshot", "Read a UI state snapshot", "none", "object{state}"),
    ("java.runtime.list", "List detected Java runtimes", "none", "array{runtime}"),
    ("java.runtime.detect", "Detect installed Java runtimes", "none", "array{runtime}"),
    ("java.runtime.select", "Select the Java runtime for an instance", "target:string, runtime:string", "object{selected}"),
    ("java.runtime.install", "Install a managed Java runtime", "version:string", "object{installed}"),
    ("java.runtime.remove", "Remove a managed Java runtime", "target:string", "object{removed}"),
    ("java.args.set", "Set JVM arguments", "target:string, args:array", "object{args}"),
    ("java.memory.set", "Set JVM memory limits", "target:string, max_mb:number", "object{memory}"),
    ("java.compat.check", "Check Java compatibility for a version", "version:string, runtime?:string", "object{compatible}"),
    ("server.create", "Create a server profile", "name:string, version:string", "object{id}"),
    ("server.start", "Start a server", "target:string", "object{started}"),
    ("server.stop", "Stop a server", "target:string", "object{stopped}"),
    ("server.list", "List server profiles", "none", "array{server}"),
    ("server.port.check", "Check whether a port is free", "port:number", "object{free}"),
    ("server.upnp.probe", "Probe UPnP gateway support", "none", "object{supported}"),
    ("server.motd.set", "Set the server MOTD", "target:string, motd:string", "object{motd}"),
    ("server.whitelist.edit", "Edit the server whitelist", "target:string, players:array", "object{whitelist}"),
    ("server.tps.read", "Read server TPS", "target:string", "object{tps}"),
    ("server.log.tail", "Tail server logs", "target:string, lines?:number", "array{line}"),
    ("world.list", "List worlds", "none", "array{world}"),
    ("world.open", "Open a world folder", "target:string", "object{opened}"),
    ("world.delete", "Delete a world", "target:string", "object{deleted}"),
    ("world.backup", "Back up a world", "target:string", "object{backup}"),
    ("world.seed.read", "Read the real world seed", "target:string", "object{seed}"),
    ("world.seed.overlay.add", "Add a seed display overlay", "target:string, label:string", "object{overlay}"),
    ("world.seed.overlay.view", "View seed display overlays", "target:string", "array{overlay}"),
    ("world.map.render", "Render a world map preview", "target:string", "object{preview}"),
    ("world.nbt.read", "Read world NBT data", "target:string", "object{nbt}"),
    ("world.explore.start", "Start a world exploration view", "target:string", "object{started}"),
    ("skin.list", "List skins", "none", "array{skin}"),
    ("skin.preview.render", "Render a skin preview", "target:string", "object{preview}"),
    ("skin.draft.create", "Create a skin draft", "name:string", "object{id}"),
    ("skin.draft.save", "Save a skin draft", "target:string", "object{saved}"),
    ("skin.draft.delete", "Delete a skin draft", "target:string", "object{deleted}"),
    ("skin.draft.restore", "Restore a skin draft", "target:string", "object{restored}"),
    ("skin.activate", "Activate a skin", "target:string", "object{active}"),
    ("skin.character.create", "Create a skin character", "name:string", "object{id}"),
    ("skin.texture.export", "Export a skin texture", "target:string, path:string", "object{path}"),
    ("projection.file.list", "List projection files", "none", "array{file}"),
    ("projection.format.read", "Read a projection file format", "target:string", "object{format}"),
    ("projection.decision.step", "Advance a projection decision step", "target:string", "object{step}"),
    ("projection.scale.set", "Set projection scale", "scale:number", "object{scale}"),
    ("projection.view.set", "Set projection view mode", "view:string", "object{view}"),
    ("projection.preview.render", "Render a projection preview", "target:string", "object{preview}"),
    ("projection.workshop.open", "Open a workshop item", "target:string", "object{opened}"),
    ("projection.entry.register", "Register a projection entry", "target:string, kind:string", "object{entry}"),
    ("projection.path.validate", "Validate a projection path", "path:string", "object{valid}"),
    ("backup.create", "Create a backup", "target:string", "object{backup}"),
    ("backup.list", "List backups", "none", "array{backup}"),
    ("backup.restore", "Restore a backup", "target:string", "object{restored}"),
    ("backup.delete", "Delete a backup", "target:string", "object{deleted}"),
    ("backup.migrate", "Migrate backups to a new location", "target:string", "object{migrated}"),
    ("backup.verify", "Verify a backup", "target:string", "object{valid}"),
    ("backup.schedule.set", "Set the backup schedule", "interval:string", "object{schedule}"),
    ("backup.snapshot.read", "Read a backup snapshot", "target:string", "object{snapshot}"),
    ("notice.list", "List notices", "none", "array{notice}"),
    ("notice.read", "Read one notice", "target:string", "object{notice}"),
    ("notice.dismiss", "Dismiss a notice", "target:string", "object{dismissed}"),
    ("notice.sponsor.open", "Open the sponsor page", "none", "object{opened}"),
    ("notice.publish", "Publish a notice as owner", "title:string, body:string", "object{notice}"),
    ("notice.subscribe", "Subscribe to notice updates", "topic:string", "object{subscribed}"),
    ("notice.center.open", "Open the notice center", "none", "object{opened}"),
    ("notice.history.clear", "Clear notice history", "none", "object{cleared}"),
    ("diagnostics.log.read", "Read the internal diagnostic log", "none", "object{lines}"),
    ("diagnostics.log.tail", "Tail the diagnostic log", "lines?:number", "array{line}"),
    ("diagnostics.audit.read", "Read the internal diagnostics audit", "none", "object{lines}"),
    ("diagnostics.audit.watch", "Watch diagnostics audit events", "none", "object{watching}"),
    ("diagnostics.report.generate", "Generate a diagnostics report", "none", "object{report}"),
    ("diagnostics.report.export", "Export a diagnostics report", "path:string", "object{path}"),
    ("diagnostics.diag_line.emit", "Emit one diagnostics line", "line:string", "object{emitted}"),
    ("diagnostics.health.read", "Read runtime health", "none", "object{healthy}"),
    ("diagnostics.crash.report", "Report a crash", "reason:string", "object{recorded}"),
    ("model.translate.invoke", "Invoke the translation model slot", "text:array, target_locale:string", "object{translations}"),
    ("model.rank.invoke", "Invoke the ranking model slot", "query:string, documents:array", "object{results}"),
    ("model.slot.list", "List model slots", "none", "array{slot}"),
    ("model.slot.register", "Register a model slot", "slot:string, provider:string", "object{slot}"),
    ("model.provider.bind", "Bind a provider to a model slot", "slot:string, provider:string", "object{bound}"),
    ("model.phase.read", "Read model slot phase", "slot?:string", "object{phase}"),
    ("model.pending.read", "Read pending model requests", "slot?:string", "object{pending}"),
    ("model.fallback.run", "Run the model fallback path", "slot:string", "object{result}"),
    ("network.mirror.list", "List network mirrors", "none", "array{mirror}"),
    ("network.mirror.set", "Select a network mirror", "mirror:string", "object{mirror}"),
    ("network.region.detect", "Detect the network region", "none", "object{region}"),
    ("network.request.send", "Send a request through the launcher gateway", "target:string, method:string", "object{response}"),
    ("network.endpoint.read", "Read the internal endpoint table", "none", "object{endpoints}"),
    ("network.endpoint.set", "Set a network endpoint as owner", "key:string, value:string", "object{endpoint}"),
    ("network.doh.toggle", "Toggle DNS-over-HTTPS", "enabled:bool", "object{doh}"),
    ("network.lan.discover", "Discover LAN peers", "none", "array{peer}"),
    ("network.lan.pair", "Pair with a LAN peer", "peer:string", "object{paired}"),
    ("network.proxy.set", "Set the proxy configuration", "proxy:string", "object{proxy}"),
    ("installer.page.read", "Read installer wizard page", "none", "object{page}"),
    ("installer.component.list", "List installer components", "none", "array{component}"),
    ("installer.component.toggle", "Toggle an installer component", "component:string", "object{enabled}"),
    ("installer.dir.set", "Set the install directory", "path:string", "object{dir}"),
    ("installer.dir.validate", "Validate an install directory", "path:string", "object{valid}"),
    ("installer.progress.read", "Read installer progress", "none", "object{percent}"),
    ("installer.progress.render", "Render installer progress", "percent:number", "object{rendered}"),
    ("installer.start", "Start installation", "dir:string, components?:array", "object{started}"),
    ("installer.rollback", "Roll back an installation", "target:string", "object{rolled_back}"),
    ("cli.command.list", "List CLI commands", "none", "array{command}"),
    ("cli.command.run", "Run a CLI command", "command:string, args?:array", "object{output}"),
    ("cli.command.delete", "Delete a CLI command entry", "target:string", "object{deleted}"),
    ("cli.command.restrict", "Restrict CLI command execution as owner", "command:string, restricted:bool", "object{restricted}"),
    ("cli.session.read", "Read CLI session info", "none", "object{session}"),
    ("cli.history.read", "Read CLI history", "none", "array{entry}"),
    ("cli.history.clear", "Clear CLI history", "none", "object{cleared}"),
    ("cli.output.capture", "Capture CLI output", "none", "object{output}"),
    ("storage.cache.read", "Read cache stats", "none", "object{cache}"),
    ("storage.cache.clear", "Clear cache", "none", "object{cleared}"),
    ("storage.file.list", "List files under a path", "target:string", "array{file}"),
    ("storage.file.read", "Read a file", "target:string", "object{content}"),
    ("storage.file.write", "Write a file", "target:string, content:string", "object{written}"),
    ("storage.file.delete", "Delete a file", "target:string", "object{deleted}"),
    ("storage.path.validate", "Validate a storage path", "path:string", "object{valid}"),
    ("storage.protected.read", "Direct protected storage read (permanently denied)", "target:string", "never"),
    ("lifecycle.plugin.load", "Load a plugin (self-management denied)", "target:string", "object{loaded}"),
    ("lifecycle.plugin.unload", "Unload a plugin (self-management denied)", "target:string", "object{unloaded}"),
    ("lifecycle.host.shutdown", "Shut the host down as owner", "target:string", "object{shutdown}"),
    ("lifecycle.host.restart", "Restart the host as owner", "target:string", "object{restart}"),
    ("lifecycle.deps.resolve", "Resolve plugin dependencies", "target:string", "object{dependencies}"),
    ("lifecycle.ready.check", "Check plugin readiness", "target:string", "object{ready}"),
    ("lifecycle.state.dump", "Dump internal lifecycle state", "none", "object{state}"),
    ("lifecycle.self.manage", "Lifecycle self-management (always denied)", "target:string", "never"),
    ("firstrun.state.read", "Read first-run wizard state", "none", "object{steps, finished}"),
    ("firstrun.step.add", "Add a first-run wizard step", "id:string, required:bool", "object{steps}"),
    ("firstrun.step.remove", "Remove a first-run wizard step", "id:string", "object{steps}"),
    ("firstrun.step.advance", "Advance to the next wizard step", "none", "object{step}"),
    ("firstrun.step.back", "Go back to the previous wizard step", "none", "object{step}"),
    ("firstrun.step.skip", "Skip an optional wizard step", "id:string", "object{skipped}"),
    ("firstrun.finish", "Finish the first-run wizard", "none", "object{finished}"),
    ("firstrun.reset", "Reset first-run state", "none", "object{reset}"),
    ("popup.registry.list", "List registered popups", "none", "array{popup}"),
    ("popup.open", "Open a registered popup", "target:string", "object{open}"),
    ("popup.open_all", "Open all registered popups", "none", "object{opened}"),
    ("popup.close", "Close a popup with a close action", "target:string, action:string", "object{closed}"),
    ("popup.close_all", "Close all open popups", "none", "object{closed}"),
    ("popup.force_close_all", "Force close every popup", "none", "object{closed}"),
    ("popup.state.read", "Read popup state and missing close paths", "none", "object{open, missing}"),
    ("popup.audit.read", "Read the internal popup audit", "none", "object{events}"),
    ("search.query", "Run a filtered search query", "query:string, scope?:string", "array{result}"),
    ("search.filter.add", "Add a search filter condition", "dimension:string, op:string, value:string", "object{filter}"),
    ("search.filter.remove", "Remove a search filter condition", "id:string", "object{removed}"),
    ("search.filter.toggle", "Enable or disable a search filter", "id:string, enabled:bool", "object{filter}"),
    ("search.exclude.edit", "Add or remove an exclude term", "term:string, remove?:bool", "object{excludes}"),
    ("search.history.read", "Read search history", "none", "array{term}"),
    ("search.history.clear", "Clear search history", "none", "object{cleared}"),
    ("search.scope.set", "Set search scope and sort order", "scope:string, sort?:string", "object{scope}"),
    ("widget.layout.read", "Read widget layout", "none", "object{slots, mode}"),
    ("widget.slot.add", "Add a widget slot", "id:string, pinned:bool", "object{slots}"),
    ("widget.slot.remove", "Remove a widget slot", "id:string", "object{slots}"),
    ("widget.slot.move", "Move a widget slot to an index", "id:string, index:number", "object{slots}"),
    ("widget.slot.pin", "Toggle widget slot pin state", "id:string", "object{pinned}"),
    ("widget.mode.set", "Set widget layout mode", "mode:string", "object{mode}"),
    ("widget.layout.reset", "Reset widget layout", "none", "object{reset}"),
    ("widget.layout.snapshot", "Read the internal widget layout snapshot", "none", "object{layout}"),
    ("studio.entry.list", "List studio image entries", "none", "array{entry}"),
    ("studio.entry.add", "Add a studio image entry", "id:string, format:string, path:string", "object{entry}"),
    ("studio.entry.remove", "Remove a studio image entry", "id:string", "object{removed}"),
    ("studio.format.set", "Set a studio image format", "id:string, format:string", "object{format}"),
    ("studio.target_px.set", "Set a studio image target size", "id:string, target_px:number", "object{target_px}"),
    ("studio.fit.set", "Set a studio image fit flag", "id:string, fit:bool", "object{fit}"),
    ("studio.entry.export", "Export a studio image entry", "id:string, path:string", "object{path}"),
    ("studio.preset.apply", "Apply a studio preset", "preset:string", "object{applied}"),
    ("consent.state.read", "Read consent state", "none", "object{consent}"),
    ("consent.check", "Check whether consent is required", "none", "object{decision}"),
    ("consent.grant", "Grant consent as owner", "policy:string", "object{granted}"),
    ("consent.decline", "Decline consent as owner", "none", "object{declined}"),
    ("consent.revoke_all", "Revoke all consent as owner", "none", "object{revoked}"),
    ("consent.policy.read", "Read the consent policy digest", "none", "object{digest}"),
    ("consent.popup.require", "Require consent popups to be registered", "ids:array", "object{registered}"),
    ("consent.audit.read", "Read the internal consent audit", "none", "object{events}"),
    ("region.status.read", "Read region status", "none", "object{region}"),
    ("region.detect", "Detect the current region", "none", "object{region}"),
    ("region.evaluate", "Evaluate region policy for an input", "region?:string", "object{outcome}"),
    ("region.policy.read", "Read the region policy", "none", "object{policy}"),
    ("region.offline.check", "Check whether offline account mode is restricted", "none", "object{restricted}"),
    ("region.diagnostic.read", "Read the internal region diagnostic payload", "none", "object{diagnostic}"),
    ("region.cache.refresh", "Refresh the cached region decision", "none", "object{cached}"),
    ("region.override.set", "Override the region decision as owner", "region:string", "object{region}"),
    ("generator.session.list", "List generator sessions", "none", "array{session}"),
    ("generator.session.create", "Create a generator session", "id:string, kind:string, format:string, input:string", "object{session}"),
    ("generator.session.remove", "Remove a generator session", "id:string", "object{removed}"),
    ("generator.session.input.set", "Set a generator session input", "id:string, input:string", "object{session}"),
    ("generator.session.run", "Run a generator session", "id:string", "object{result}"),
    ("generator.translation.add", "Add a generator translation entry", "id:string, key:string, value:string", "object{translation}"),
    ("generator.translation.remove", "Remove a generator translation entry", "id:string, key:string", "object{removed}"),
    ("generator.history.clear", "Clear generator input history", "none", "object{cleared}"),
    ("integrity.verify", "Verify a software artifact against its baseline", "target:string", "object{outcome}"),
    ("integrity.baseline.read", "Read the integrity baseline", "none", "object{baseline}"),
    ("integrity.baseline.set", "Set the integrity baseline as owner", "digest:string", "object{baseline}"),
    ("integrity.signature.verify", "Verify a signature over an artifact", "target:string, signature:string", "object{valid}"),
    ("integrity.drift.report", "Report integrity drift", "none", "object{drift}"),
    ("integrity.selfcheck.run", "Run an integrity self-check", "none", "object{selfcheck}"),
    ("integrity.policy.read", "Read the integrity policy", "none", "object{policy}"),
    ("integrity.audit.read", "Read the internal integrity audit", "none", "object{events}"),
    ("stats.totals.read", "Read play-time totals", "none", "object{totals}"),
    ("stats.session.start", "Start a play session", "instance:string", "object{session_id}"),
    ("stats.session.end", "End a play session", "session_id:number", "object{outcome}"),
    ("stats.session.list", "List play sessions", "none", "array{session}"),
    ("stats.trend.read", "Read play-time trend", "range?:string", "array{point}"),
    ("stats.export", "Export play statistics", "path:string", "object{path}"),
    ("stats.reset", "Reset play statistics", "none", "object{reset}"),
    ("stats.aggregate.read", "Read internal aggregated play statistics", "none", "object{aggregate}"),
    ("extension.slot.list", "List extension slots", "none", "array{slot}"),
    ("extension.slot.state", "Read one extension slot state", "slot:string", "object{state}"),
    ("extension.install.begin", "Begin an extension install request", "slot:string", "object{request}"),
    ("extension.install.accept", "Accept an extension install response", "slot:string, response:object", "object{decision}"),
    ("extension.gate.query", "Query a feature gate", "key:string", "object{enabled}"),
    ("extension.gate.evaluate", "Evaluate a feature gate input", "key:string, context?:object", "object{outcome}"),
    ("extension.auto_disable.read", "Read auto-disable state", "none", "object{disabled}"),
    ("extension.policy.read", "Read the extension policy", "none", "object{policy}"),
    ("launch.progress.read", "Read launch progress", "none", "object{percent, phase}"),
    ("launch.phase.advance", "Advance the launch phase", "phase:string", "object{phase}"),
    ("launch.cancel", "Cancel an in-flight launch", "none", "object{cancelled}"),
    ("launch.fail", "Mark the launch as failed", "reason:string", "object{failed}"),
    ("launch.sequence.read", "Read the full launch phase sequence", "none", "object{sequence}"),
    ("launch.state.snapshot", "Read a launch state snapshot", "none", "object{state}"),
    ("launch.timeline.read", "Read the internal launch timeline", "none", "object{timeline}"),
    ("launch.progress.reset", "Reset launch progress", "none", "object{reset}"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiDoc {
    pub id: String,
    pub summary: String,
    pub params: String,
    pub returns: String,
    pub stability: &'static str,
}

pub fn stability_for(tier: ApiTier) -> &'static str {
    match tier {
        ApiTier::Outer => STABILITY_STABLE,
        ApiTier::Inner => STABILITY_BETA,
        ApiTier::Core => STABILITY_INTERNAL,
    }
}

fn row_to_doc(id: &str, summary: &str, params: &str, returns: &str, tier: ApiTier) -> ApiDoc {
    ApiDoc {
        id: id.to_string(),
        summary: summary.to_string(),
        params: params.to_string(),
        returns: returns.to_string(),
        stability: stability_for(tier),
    }
}

pub fn doc(id: &str) -> Option<ApiDoc> {
    let s = spec(id)?;
    let row = API_DOCS.iter().find(|(doc_id, ..)| *doc_id == id)?;
    Some(row_to_doc(row.0, row.1, row.2, row.3, s.tier))
}

pub fn all_docs() -> Vec<ApiDoc> {
    API_DOCS
        .iter()
        .filter_map(|(id, summary, params, returns)| {
            let s = spec(id)?;
            Some(row_to_doc(id, summary, params, returns, s.tier))
        })
        .collect()
}

pub fn docs_by_domain(domain: &str) -> Vec<ApiDoc> {
    all_docs()
        .into_iter()
        .filter(|d| d.id.split('.').next() == Some(domain))
        .collect()
}

pub fn doc_count() -> usize {
    API_DOCS.len()
}

/// Fail-closed two-way check: every catalogue API has exactly one doc row and
/// every doc row points at a real catalogue API.
pub fn validate_docs() -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for (id, summary, params, returns) in API_DOCS {
        if !seen.insert(*id) {
            return Err(format!("duplicate_doc:{}", id));
        }
        if spec(id).is_none() {
            return Err(format!("orphan_doc:{}", id));
        }
        if summary.trim().is_empty() || params.trim().is_empty() || returns.trim().is_empty() {
            return Err(format!("empty_doc_field:{}", id));
        }
    }
    for s in crate::plugins::api_catalog::all_apis() {
        if !seen.contains(s.id.as_str()) {
            return Err(format!("missing_doc:{}", s.id));
        }
    }
    Ok(())
}

/// Spec + doc merged view used by the CLI and the contract snapshot.
pub fn describe(id: &str) -> Option<Value> {
    let s = spec(id)?;
    let d = doc(id)?;
    Some(json!({
        "id": d.id,
        "domain": s.domain,
        "tier": s.tier.code(),
        "flags": s.flags.iter().collect::<Vec<&String>>(),
        "stability": d.stability,
        "summary": d.summary,
        "params": d.params,
        "returns": d.returns,
        "needs_confirmation": s.needs_confirmation(),
        "api_version": API_DOC_VERSION,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::api_catalog::{all_apis, ApiTier};

    #[test]
    fn docs_cover_every_api_exactly_once() {
        assert_eq!(validate_docs(), Ok(()));
        assert_eq!(doc_count(), all_apis().len());
        let ids: std::collections::BTreeSet<&str> = API_DOCS.iter().map(|r| r.0).collect();
        assert_eq!(ids.len(), API_DOCS.len());
    }

    #[test]
    fn stability_follows_tier() {
        for s in all_apis() {
            let d = doc(&s.id).expect("doc exists");
            let expected = match s.tier {
                ApiTier::Outer => "stable",
                ApiTier::Inner => "beta",
                ApiTier::Core => "internal",
            };
            assert_eq!(d.stability, expected, "{}", s.id);
        }
    }

    #[test]
    fn describe_merges_spec_and_doc() {
        let v = describe("download.progress.read").unwrap();
        assert_eq!(v["domain"], "download");
        assert_eq!(v["tier"], "outer");
        assert_eq!(v["stability"], "stable");
        assert_eq!(v["needs_confirmation"], false);
        assert_eq!(v["api_version"], API_DOC_VERSION);
        assert!(v["summary"].as_str().map(|s| !s.is_empty()).unwrap_or(false));
        assert!(describe("does.not.exist").is_none());
    }

    #[test]
    fn docs_by_domain_matches_catalog_domain() {
        let rows = docs_by_domain("download");
        assert_eq!(rows.len(), 12);
        assert!(rows.iter().all(|d| d.id.starts_with("download.")));
        let new_rows = docs_by_domain("firstrun");
        assert_eq!(new_rows.len(), 8);
        assert_eq!(new_rows[0].stability, "stable");
    }

    #[test]
    fn validation_rejects_orphans_and_missing_rows() {
        let mut seen: std::collections::BTreeSet<&str> =
            API_DOCS.iter().map(|r| r.0).collect();
        assert!(seen.insert("not.in.catalog"));
        assert!(spec("not.in.catalog").is_none());
        seen.remove("not.in.catalog");
        seen.remove("launcher.boot.read_state");
        assert!(spec("launcher.boot.read_state").is_some());
        assert!(!seen.contains("launcher.boot.read_state"));
    }
}
