# KCU Launcher API 参考

> 本文件由 `scripts/api_reference.py` 从 `src/plugins/api_catalog.rs` 与
> `src/plugins/api_docs.rs` 生成，请勿手工修改；改契约请改源表后重跑脚本。

## 概览

| 项 | 值 |
| --- | --- |
| API 总数 | 367 |
| 功能域 | 40 |
| 分层 | outer 334 / inner 25 / core 8 |
| 内置可执行处理器 | 17 |
| 契约版本 | 1.0.0 |

### 分层与稳定性

| 层 | 稳定性 | 可见范围 |
| --- | --- | --- |
| `outer` | stable | 所有插件默认可用（受标记约束） |
| `inner` | beta | 仅 owner 认证的插件与 owner |
| `core` | internal | 仅抽象调用，永不直接读、永不离开本机 |

### 标记含义

| 标记 | 含义 |
| --- | --- |
| `read` / `write` | 只读 / 写入语义 |
| `destructive` + `confirm` | 破坏性操作，需用户确认；owner 可一键授权 |
| `selfdeny` | 目标解析为调用者自身时拒绝（含别名与委托链尾） |
| `deny_all` | 任何角色任何条件都拒绝 |
| `protected` + `localonly` + `audit` | 核心保护层：只可抽象调用、仅本机、写审计 |
| `direct_read_denied` | 直接读取永远拒绝 |
| `abstract` | 仅返回执行码，不返回凭据原文 |
| `owner` | 仅 owner 可调用 |
| `certified` | 需要 owner 认证的内层插件 |
| `network` / `model` / `ui` / `lifecycle` | 语义分类标记 |

### 统一调用响应字段

`ok` · `allowed` · `code` · `decision` · `api` · `tier` · `request_id` · `audit_seq` · `result`

待确认时额外返回 `pending_id`；凭据类核心 API 的 `result.token` 恒为 `null`。

### 内置可执行处理器

- `launcher.boot.read_build_info` → `h_build_info`
- `launcher.boot.health_probe` → `h_health_probe`
- `launcher.boot.read_state` → `h_boot_state`
- `launcher.boot.select_mode` → `h_select_mode`
- `security.policy.read` → `h_security_policy`
- `route.table.read` → `h_route_table`
- `route.table.resolve` → `h_route_resolve`
- `route.tier.query` → `h_tier_query`
- `route.outer.query` → `h_outer_query`
- `cli.command.list` → `h_cli_commands`
- `model.slot.list` → `h_model_slots`
- `model.translate.invoke` → `h_translate`
- `model.rank.invoke` → `h_rank`
- `diagnostics.health.read` → `h_diag_health`
- `settings.validate` → `h_settings_validate`
- `storage.path.validate` → `h_path_validate`
- `popup.state.read` → `h_popup_state`

## launcher

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `launcher.boot.read_state` | outer | stable | read | Read current launcher boot state | none | object{state, mode} |
| `launcher.boot.select_mode` | outer | stable | write | Select launcher boot mode | mode:string | object{mode} |
| `launcher.boot.shutdown` | outer | stable | lifecycle, destructive, confirm | Shut the launcher down | target:string | object{shutdown} |
| `launcher.boot.restart` | outer | stable | lifecycle, destructive, confirm | Restart the launcher | target:string | object{restart} |
| `launcher.boot.check_update` | outer | stable | read, network | Check for a launcher update | channel?:string | object{available, version} |
| `launcher.boot.apply_update` | outer | stable | write, destructive, confirm | Apply a downloaded launcher update | version:string | object{applied} |
| `launcher.boot.switch_channel` | outer | stable | write, confirm | Switch the update channel | channel:string | object{channel} |
| `launcher.boot.read_build_info` | outer | stable | read | Read build and API version info | none | object{name, version, api_version} |
| `launcher.boot.lock_session` | outer | stable | write, confirm | Lock the launcher session | target:string | object{locked} |
| `launcher.boot.unlock_session` | outer | stable | write, confirm | Unlock the launcher session | target:string | object{locked} |
| `launcher.boot.health_probe` | outer | stable | read | Probe launcher health and catalog validity | none | object{healthy, apis} |
| `launcher.boot.route_internal` | inner | beta | read, certified | Read the internal boot route table | none | object{routes} |

## instance

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `instance.list` | outer | stable | read | List game instances | none | array{instance} |
| `instance.create` | outer | stable | write, confirm | Create a game instance | name:string, version:string | object{id} |
| `instance.delete` | outer | stable | destructive, confirm | Delete a game instance | target:string | object{deleted} |
| `instance.rename` | outer | stable | write, confirm | Rename a game instance | target:string, name:string | object{id, name} |
| `instance.duplicate` | outer | stable | write, confirm | Duplicate a game instance | target:string, name:string | object{id} |
| `instance.import` | outer | stable | write, confirm | Import a game instance archive | target:string, path:string | object{id} |
| `instance.export` | outer | stable | write, confirm | Export a game instance archive | target:string, path:string | object{path} |
| `instance.switch_active` | outer | stable | write | Switch the active instance | target:string | object{active} |
| `instance.read_meta` | outer | stable | read | Read instance metadata | target:string | object{meta} |
| `instance.repair` | outer | stable | write, confirm | Repair an instance installation | target:string | object{repaired} |
| `instance.pin` | outer | stable | write | Pin or unpin an instance | target:string, pinned:bool | object{pinned} |
| `instance.audit_state` | inner | beta | read, certified | Read the internal instance audit state | none | object{instances} |

## version

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `version.list` | outer | stable | read | List available game versions | none | array{version} |
| `version.install` | outer | stable | write, confirm | Install a game version | version:string, loader?:string | object{installed} |
| `version.remove` | outer | stable | destructive, confirm | Remove an installed version | target:string | object{removed} |
| `version.set_default` | outer | stable | write | Set the default game version | version:string | object{default} |
| `version.resolve_loader` | outer | stable | read | Resolve a loader for a version | version:string, loader:string | object{loader} |
| `version.check_compat` | outer | stable | read | Check version and loader compatibility | version:string, loader:string | object{compatible} |
| `version.install_fabric` | outer | stable | write, confirm | Install the Fabric loader | version:string, loader_version:string | object{installed} |
| `version.install_api` | outer | stable | write, confirm | Install a modding API layer | version:string, api:string | object{installed} |
| `version.rollback` | outer | stable | destructive, confirm | Roll back to a previous version | target:string, version:string | object{rolled_back} |
| `version.read_manifest` | outer | stable | read | Read a version manifest | target:string | object{manifest} |

## auth

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `auth.list_accounts` | outer | stable | read | List stored accounts | none | array{account} |
| `auth.add_account` | outer | stable | write, confirm | Add an account | type:string, label:string | object{id} |
| `auth.remove_account` | outer | stable | destructive, confirm | Remove an account | target:string | object{removed} |
| `auth.switch_account` | outer | stable | write, confirm | Switch the active account | target:string | object{active} |
| `auth.refresh_token` | core | internal | protected, localonly, audit, abstract | Refresh the stored credential through the host | scope:string | object{performed, token} |
| `auth.read_token_file` | core | internal | protected, localonly, audit, direct_read_denied | Direct token file read (permanently denied) | target:string | never |
| `auth.use_credential` | core | internal | protected, localonly, audit, abstract | Use a credential abstractly inside the host | scope:string, operation:string | object{performed, token} |
| `auth.pair_code_start` | outer | stable | write, confirm | Start a device pair-code login | none | object{code, expires} |
| `auth.pair_code_poll` | outer | stable | read | Poll a device pair-code login | code:string | object{status} |
| `auth.login_page_replace` | outer | stable | destructive, confirm, owner | Replace the built-in login page | target:string, digest:string | object{replaced} |
| `auth.login_page_verify` | outer | stable | read | Verify the built-in login page digest | none | object{valid} |

## download

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `download.queue.add` | outer | stable | write | Add a download task to the queue | target:string, url_ref:string | object{task_id} |
| `download.queue.pause` | outer | stable | write | Pause a download task | target:string | object{paused} |
| `download.queue.resume` | outer | stable | write | Resume a download task | target:string | object{resumed} |
| `download.queue.cancel` | outer | stable | write, confirm | Cancel a download task | target:string | object{cancelled} |
| `download.queue.retry` | outer | stable | write | Retry a failed download task | target:string | object{retried} |
| `download.queue.clear` | outer | stable | destructive, confirm | Clear finished download tasks | none | object{cleared} |
| `download.progress.read` | outer | stable | read | Read one download task progress | target:string | object{percent, state} |
| `download.progress.aggregate` | outer | stable | read | Read aggregate download progress | none | object{percent, active} |
| `download.mirror.select` | outer | stable | write, confirm | Select the active download mirror | mirror:string | object{mirror} |
| `download.mirror.list` | outer | stable | read | List download mirrors | none | array{mirror} |
| `download.history.read` | outer | stable | read | Read download history | none | array{entry} |
| `download.history.clear` | outer | stable | destructive, confirm | Clear download history | none | object{cleared} |

## mod

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `mod.search` | outer | stable | read, network | Search mods in the configured sources | query:string, source?:string | array{mod} |
| `mod.detail.read` | outer | stable | read, network | Read mod details | target:string | object{mod} |
| `mod.install` | outer | stable | write, confirm | Install a mod into an instance | target:string, instance:string | object{installed} |
| `mod.uninstall` | outer | stable | destructive, confirm | Uninstall a mod from an instance | target:string, instance:string | object{removed} |
| `mod.update` | outer | stable | write, confirm | Update an installed mod | target:string, instance:string | object{updated} |
| `mod.enable` | outer | stable | write | Enable an installed mod | target:string, instance:string | object{enabled} |
| `mod.disable` | outer | stable | write | Disable an installed mod | target:string, instance:string | object{disabled} |
| `mod.dependency.resolve` | outer | stable | read | Resolve mod dependencies | target:string | object{dependencies} |
| `mod.translate.request` | outer | stable | model | Request mod translation through a model slot | target:string, locale:string | object{pending} |
| `mod.rank.request` | outer | stable | model | Request mod ranking through a model slot | target:string, query:string | object{pending} |
| `mod.collection.list` | outer | stable | read | List mod collections | none | array{collection} |
| `mod.collection.add` | outer | stable | write | Add a mod to a collection | target:string, collection:string | object{added} |

## plugin

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `plugin.list` | outer | stable | read | List installed plugins | none | array{plugin} |
| `plugin.install` | outer | stable | write, confirm | Install a plugin package | target:string, path:string | object{installed} |
| `plugin.unload` | outer | stable | destructive, confirm, selfdeny | Unload a plugin (self-management denied) | target:string | object{unloaded} |
| `plugin.enable` | outer | stable | write, selfdeny | Enable a plugin (self-management denied) | target:string | object{enabled} |
| `plugin.disable` | outer | stable | write, selfdeny | Disable a plugin (self-management denied) | target:string | object{disabled} |
| `plugin.upgrade` | outer | stable | write, confirm, selfdeny | Upgrade a plugin (self-management denied) | target:string, version?:string | object{upgraded} |
| `plugin.delete` | outer | stable | destructive, confirm, selfdeny | Delete a plugin (self-management denied) | target:string | object{deleted} |
| `plugin.grant` | outer | stable | write, confirm, selfdeny | Grant a capability to a plugin (self-management denied) | target:string, capability:string | object{granted} |
| `plugin.blacklist.add` | outer | stable | write, confirm, selfdeny | Blacklist a plugin (self-management denied) | target:string | object{blacklisted} |
| `plugin.blacklist.remove` | outer | stable | write, confirm, selfdeny | Remove a plugin from the blacklist (self-management denied) | target:string | object{unlisted} |
| `plugin.alias.set` | outer | stable | write, confirm, selfdeny | Set a plugin alias (self-management denied) | target:string, alias:string | object{alias} |
| `plugin.self.manage` | outer | stable | destructive, confirm, selfdeny, deny_all | Plugin self-management (always denied) | target:string | never |
| `plugin.api.expose` | outer | stable | write | Expose a plugin API | name:string, version:string | object{id} |

## security

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `security.confirm.pending` | outer | stable | read | List confirmations waiting for the owner | none | object{count, pending} |
| `security.confirm.one` | outer | stable | write, confirm | Confirm one pending operation as owner | api:string, target:string | object{confirmed} |
| `security.confirm.approve_all` | outer | stable | write, confirm, owner | Approve every pending confirmation for this session | none | object{granted} |
| `security.confirm.revoke_all` | outer | stable | write, confirm, owner | Revoke session-wide confirmation approval | none | object{revoked} |
| `security.protected.list` | inner | beta | read, certified | List protected core resources | none | array{resource} |
| `security.protected.read_raw` | core | internal | protected, localonly, audit, direct_read_denied | Direct protected raw read (permanently denied) | target:string | never |
| `security.credential.use` | core | internal | protected, localonly, audit, abstract | Use a protected credential abstractly | scope:string, operation:string | object{performed, token} |
| `security.credential.sign` | core | internal | protected, localonly, audit, abstract | Sign with a protected credential abstractly | scope:string, operation:string | object{performed, token} |
| `security.audit.read` | inner | beta | read, certified | Read the security audit trail | none | object{lines} |
| `security.audit.export` | inner | beta | write, confirm, certified | Export the security audit trail | path:string | object{exported} |
| `security.policy.read` | outer | stable | read | Read the active security policy | none | object{policy} |
| `security.policy.set` | outer | stable | write, confirm, owner | Set the security policy as owner | policy:object | object{policy} |

## route

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `route.table.read` | inner | beta | read, certified | Read the full API routing table | none | object{apis} |
| `route.table.resolve` | inner | beta | read, certified | Resolve one API routing entry | api:string | object{entry} |
| `route.tier.query` | inner | beta | read, certified | Query the tier of an API | api:string | object{tier} |
| `route.plugin.certify` | outer | stable | write, owner, certify | Certify a plugin for the inner layer as owner | plugin:string | object{certified} |
| `route.plugin.revoke` | outer | stable | write, confirm, owner | Revoke a plugin inner certification as owner | plugin:string | object{revoked} |
| `route.plugin.list_certified` | inner | beta | read, certified | List owner-certified inner plugins | none | array{plugin} |
| `route.outer.query` | outer | stable | read | Query whether an outer API is reachable | api:string | object{reachable} |
| `route.outer.invoke` | outer | stable | write | Invoke an API through the outer route | api:string, target:string | object{result} |
| `route.inner.invoke` | inner | beta | write, certified | Invoke an API through the inner route | api:string, target:string | object{result} |
| `route.core.abstract_call` | core | internal | protected, localonly, audit, abstract | Call a core abstraction locally | scope:string, operation:string | object{performed, token} |

## settings

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `settings.root.read` | outer | stable | read | Read the settings root | none | object{settings} |
| `settings.root.write` | outer | stable | write, confirm | Replace the settings root | settings:object | object{written} |
| `settings.group.list` | outer | stable | read | List settings groups | none | array{group} |
| `settings.group.read` | outer | stable | read | Read one settings group | group:string | object{group} |
| `settings.item.set` | outer | stable | write, confirm | Set one settings item | key:string, value:any | object{key, value} |
| `settings.defaults.restore` | outer | stable | destructive, confirm | Restore default settings | none | object{restored} |
| `settings.validate` | outer | stable | read | Validate a settings payload | settings:object | object{valid} |
| `settings.export` | outer | stable | write, confirm | Export settings to a payload | none | object{payload} |
| `settings.import` | outer | stable | write, confirm | Import settings from a payload | payload:object | object{imported} |
| `settings.registry.read` | inner | beta | read, certified | Read the internal settings registry | none | object{registry} |

## appearance

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `appearance.theme.list` | outer | stable | read | List available themes | none | array{theme} |
| `appearance.theme.set` | outer | stable | write, confirm | Select the active theme | theme:string | object{theme} |
| `appearance.font.set` | outer | stable | write, confirm | Set the UI font | font:string | object{font} |
| `appearance.scale.set` | outer | stable | write, confirm | Set the UI scale | scale:number | object{scale} |
| `appearance.accent.set` | outer | stable | write, confirm | Set the accent color | color:string | object{accent} |
| `appearance.background.set` | outer | stable | write, confirm | Set the background asset | asset:string | object{background} |
| `appearance.preview.render` | outer | stable | ui | Render an appearance preview | theme?:string | object{preview} |
| `appearance.reset` | outer | stable | destructive, confirm | Reset appearance overrides | none | object{reset} |
| `appearance.assets.list` | outer | stable | read | List appearance assets | none | array{asset} |

## i18n

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `i18n.locale.list` | outer | stable | read | List available locales | none | array{locale} |
| `i18n.locale.set` | outer | stable | write, confirm | Set the active locale | locale:string | object{locale} |
| `i18n.pack.load` | outer | stable | write | Load a language pack | locale:string | object{loaded} |
| `i18n.pack.read` | outer | stable | read | Read a loaded language pack | locale:string | object{pack} |
| `i18n.key.resolve` | outer | stable | read | Resolve one translation key | key:string, locale?:string | object{text} |
| `i18n.plugin.register` | outer | stable | write | Register plugin translations | plugin:string, pack:object | object{registered} |
| `i18n.fallback.trace` | outer | stable | read | Trace a translation fallback chain | key:string | object{chain} |
| `i18n.missing.report` | outer | stable | read | Report missing translation keys | locale?:string | array{key} |

## window

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `window.overlay.add` | outer | stable | ui | Add a window overlay layer | id:string, rect:array | object{added} |
| `window.overlay.remove` | outer | stable | ui | Remove a window overlay layer | id:string | object{removed} |
| `window.overlay.list` | outer | stable | read | List window overlay layers | none | array{layer} |
| `window.overlay.zorder.set` | outer | stable | write | Set overlay z-order | id:string, z:number | object{z} |
| `window.minimize` | outer | stable | ui | Minimize the launcher window | none | object{minimized} |
| `window.close` | outer | stable | ui | Close the launcher window | none | object{closed} |
| `window.geometry.read` | outer | stable | read | Read window geometry | none | object{geometry} |
| `window.resizable.set` | outer | stable | write, confirm | Set whether the window is resizable | resizable:bool | object{resizable} |
| `window.focus.read` | outer | stable | read | Read window focus state | none | object{focused} |

## ui

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `ui.page.route` | outer | stable | write | Navigate to a UI page | page:string | object{page} |
| `ui.pane.list` | outer | stable | read | List UI panes | none | array{pane} |
| `ui.pane.open` | outer | stable | ui | Open a UI pane | pane:string | object{open} |
| `ui.pane.close` | outer | stable | ui | Close a UI pane | pane:string | object{closed} |
| `ui.button.bind` | outer | stable | write | Bind a button action | button:string, action:string | object{bound} |
| `ui.dialog.open` | outer | stable | ui | Open a dialog | dialog:string | object{open} |
| `ui.dialog.confirm` | outer | stable | ui, confirm | Open a confirmation dialog | dialog:string, message:string | object{confirmed} |
| `ui.progress.render` | outer | stable | ui | Render a progress indicator | value:number | object{rendered} |
| `ui.state.snapshot` | outer | stable | read | Read a UI state snapshot | none | object{state} |

## java

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `java.runtime.list` | outer | stable | read | List detected Java runtimes | none | array{runtime} |
| `java.runtime.detect` | outer | stable | read | Detect installed Java runtimes | none | array{runtime} |
| `java.runtime.select` | outer | stable | write, confirm | Select the Java runtime for an instance | target:string, runtime:string | object{selected} |
| `java.runtime.install` | outer | stable | write, confirm | Install a managed Java runtime | version:string | object{installed} |
| `java.runtime.remove` | outer | stable | destructive, confirm | Remove a managed Java runtime | target:string | object{removed} |
| `java.args.set` | outer | stable | write, confirm | Set JVM arguments | target:string, args:array | object{args} |
| `java.memory.set` | outer | stable | write, confirm | Set JVM memory limits | target:string, max_mb:number | object{memory} |
| `java.compat.check` | outer | stable | read | Check Java compatibility for a version | version:string, runtime?:string | object{compatible} |

## server

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `server.create` | outer | stable | write, confirm | Create a server profile | name:string, version:string | object{id} |
| `server.start` | outer | stable | lifecycle, confirm | Start a server | target:string | object{started} |
| `server.stop` | outer | stable | lifecycle, confirm | Stop a server | target:string | object{stopped} |
| `server.list` | outer | stable | read | List server profiles | none | array{server} |
| `server.port.check` | outer | stable | read | Check whether a port is free | port:number | object{free} |
| `server.upnp.probe` | outer | stable | read, network | Probe UPnP gateway support | none | object{supported} |
| `server.motd.set` | outer | stable | write | Set the server MOTD | target:string, motd:string | object{motd} |
| `server.whitelist.edit` | outer | stable | write, confirm | Edit the server whitelist | target:string, players:array | object{whitelist} |
| `server.tps.read` | outer | stable | read | Read server TPS | target:string | object{tps} |
| `server.log.tail` | outer | stable | read | Tail server logs | target:string, lines?:number | array{line} |

## world

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `world.list` | outer | stable | read | List worlds | none | array{world} |
| `world.open` | outer | stable | write | Open a world folder | target:string | object{opened} |
| `world.delete` | outer | stable | destructive, confirm | Delete a world | target:string | object{deleted} |
| `world.backup` | outer | stable | write, confirm | Back up a world | target:string | object{backup} |
| `world.seed.read` | inner | beta | read, certified | Read the real world seed | target:string | object{seed} |
| `world.seed.overlay.add` | outer | stable | write | Add a seed display overlay | target:string, label:string | object{overlay} |
| `world.seed.overlay.view` | outer | stable | read | View seed display overlays | target:string | array{overlay} |
| `world.map.render` | outer | stable | ui | Render a world map preview | target:string | object{preview} |
| `world.nbt.read` | outer | stable | read | Read world NBT data | target:string | object{nbt} |
| `world.explore.start` | outer | stable | write | Start a world exploration view | target:string | object{started} |

## skin

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `skin.list` | outer | stable | read | List skins | none | array{skin} |
| `skin.preview.render` | outer | stable | ui | Render a skin preview | target:string | object{preview} |
| `skin.draft.create` | outer | stable | write | Create a skin draft | name:string | object{id} |
| `skin.draft.save` | outer | stable | write | Save a skin draft | target:string | object{saved} |
| `skin.draft.delete` | outer | stable | destructive, confirm | Delete a skin draft | target:string | object{deleted} |
| `skin.draft.restore` | outer | stable | write, confirm | Restore a skin draft | target:string | object{restored} |
| `skin.activate` | outer | stable | write | Activate a skin | target:string | object{active} |
| `skin.character.create` | outer | stable | write | Create a skin character | name:string | object{id} |
| `skin.texture.export` | outer | stable | write | Export a skin texture | target:string, path:string | object{path} |

## projection

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `projection.file.list` | outer | stable | read | List projection files | none | array{file} |
| `projection.format.read` | outer | stable | read | Read a projection file format | target:string | object{format} |
| `projection.decision.step` | outer | stable | write | Advance a projection decision step | target:string | object{step} |
| `projection.scale.set` | outer | stable | write | Set projection scale | scale:number | object{scale} |
| `projection.view.set` | outer | stable | write | Set projection view mode | view:string | object{view} |
| `projection.preview.render` | outer | stable | ui | Render a projection preview | target:string | object{preview} |
| `projection.workshop.open` | outer | stable | ui | Open a workshop item | target:string | object{opened} |
| `projection.entry.register` | outer | stable | write | Register a projection entry | target:string, kind:string | object{entry} |
| `projection.path.validate` | outer | stable | read | Validate a projection path | path:string | object{valid} |

## backup

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `backup.create` | outer | stable | write, confirm | Create a backup | target:string | object{backup} |
| `backup.list` | outer | stable | read | List backups | none | array{backup} |
| `backup.restore` | outer | stable | write, confirm | Restore a backup | target:string | object{restored} |
| `backup.delete` | outer | stable | destructive, confirm | Delete a backup | target:string | object{deleted} |
| `backup.migrate` | outer | stable | write, confirm | Migrate backups to a new location | target:string | object{migrated} |
| `backup.verify` | outer | stable | read | Verify a backup | target:string | object{valid} |
| `backup.schedule.set` | outer | stable | write, confirm | Set the backup schedule | interval:string | object{schedule} |
| `backup.snapshot.read` | outer | stable | read | Read a backup snapshot | target:string | object{snapshot} |

## notice

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `notice.list` | outer | stable | read | List notices | none | array{notice} |
| `notice.read` | outer | stable | read | Read one notice | target:string | object{notice} |
| `notice.dismiss` | outer | stable | write | Dismiss a notice | target:string | object{dismissed} |
| `notice.sponsor.open` | outer | stable | ui, network | Open the sponsor page | none | object{opened} |
| `notice.publish` | outer | stable | write, confirm, owner | Publish a notice as owner | title:string, body:string | object{notice} |
| `notice.subscribe` | outer | stable | write | Subscribe to notice updates | topic:string | object{subscribed} |
| `notice.center.open` | outer | stable | ui | Open the notice center | none | object{opened} |
| `notice.history.clear` | outer | stable | destructive, confirm | Clear notice history | none | object{cleared} |

## diagnostics

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `diagnostics.log.read` | inner | beta | read, certified | Read the internal diagnostic log | none | object{lines} |
| `diagnostics.log.tail` | outer | stable | read | Tail the diagnostic log | lines?:number | array{line} |
| `diagnostics.audit.read` | inner | beta | read, certified | Read the internal diagnostics audit | none | object{lines} |
| `diagnostics.audit.watch` | inner | beta | write, certified | Watch diagnostics audit events | none | object{watching} |
| `diagnostics.report.generate` | outer | stable | write | Generate a diagnostics report | none | object{report} |
| `diagnostics.report.export` | outer | stable | write, confirm | Export a diagnostics report | path:string | object{path} |
| `diagnostics.diag_line.emit` | outer | stable | read | Emit one diagnostics line | line:string | object{emitted} |
| `diagnostics.health.read` | outer | stable | read | Read runtime health | none | object{healthy} |
| `diagnostics.crash.report` | outer | stable | write, confirm | Report a crash | reason:string | object{recorded} |

## model

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `model.translate.invoke` | outer | stable | model | Invoke the translation model slot | text:array, target_locale:string | object{translations} |
| `model.rank.invoke` | outer | stable | model | Invoke the ranking model slot | query:string, documents:array | object{results} |
| `model.slot.list` | outer | stable | read | List model slots | none | array{slot} |
| `model.slot.register` | outer | stable | write, confirm | Register a model slot | slot:string, provider:string | object{slot} |
| `model.provider.bind` | inner | beta | write, confirm, certified | Bind a provider to a model slot | slot:string, provider:string | object{bound} |
| `model.phase.read` | outer | stable | read | Read model slot phase | slot?:string | object{phase} |
| `model.pending.read` | outer | stable | read | Read pending model requests | slot?:string | object{pending} |
| `model.fallback.run` | outer | stable | model | Run the model fallback path | slot:string | object{result} |

## network

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `network.mirror.list` | outer | stable | read | List network mirrors | none | array{mirror} |
| `network.mirror.set` | outer | stable | write, confirm | Select a network mirror | mirror:string | object{mirror} |
| `network.region.detect` | outer | stable | read, network | Detect the network region | none | object{region} |
| `network.request.send` | outer | stable | write, network, confirm | Send a request through the launcher gateway | target:string, method:string | object{response} |
| `network.endpoint.read` | inner | beta | read, certified | Read the internal endpoint table | none | object{endpoints} |
| `network.endpoint.set` | outer | stable | write, confirm, owner | Set a network endpoint as owner | key:string, value:string | object{endpoint} |
| `network.doh.toggle` | outer | stable | write, confirm | Toggle DNS-over-HTTPS | enabled:bool | object{doh} |
| `network.lan.discover` | outer | stable | write, network | Discover LAN peers | none | array{peer} |
| `network.lan.pair` | outer | stable | write, network, confirm | Pair with a LAN peer | peer:string | object{paired} |
| `network.proxy.set` | outer | stable | write, confirm | Set the proxy configuration | proxy:string | object{proxy} |

## installer

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `installer.page.read` | outer | stable | read | Read installer wizard page | none | object{page} |
| `installer.component.list` | outer | stable | read | List installer components | none | array{component} |
| `installer.component.toggle` | outer | stable | write | Toggle an installer component | component:string | object{enabled} |
| `installer.dir.set` | outer | stable | write, confirm | Set the install directory | path:string | object{dir} |
| `installer.dir.validate` | outer | stable | read | Validate an install directory | path:string | object{valid} |
| `installer.progress.read` | outer | stable | read | Read installer progress | none | object{percent} |
| `installer.progress.render` | outer | stable | ui | Render installer progress | percent:number | object{rendered} |
| `installer.start` | outer | stable | write, confirm | Start installation | dir:string, components?:array | object{started} |
| `installer.rollback` | outer | stable | destructive, confirm | Roll back an installation | target:string | object{rolled_back} |

## cli

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `cli.command.list` | outer | stable | read | List CLI commands | none | array{command} |
| `cli.command.run` | outer | stable | write | Run a CLI command | command:string, args?:array | object{output} |
| `cli.command.delete` | outer | stable | destructive, confirm | Delete a CLI command entry | target:string | object{deleted} |
| `cli.command.restrict` | outer | stable | write, confirm, owner | Restrict CLI command execution as owner | command:string, restricted:bool | object{restricted} |
| `cli.session.read` | outer | stable | read | Read CLI session info | none | object{session} |
| `cli.history.read` | outer | stable | read | Read CLI history | none | array{entry} |
| `cli.history.clear` | outer | stable | destructive, confirm | Clear CLI history | none | object{cleared} |
| `cli.output.capture` | outer | stable | read | Capture CLI output | none | object{output} |

## storage

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `storage.cache.read` | outer | stable | read | Read cache stats | none | object{cache} |
| `storage.cache.clear` | outer | stable | destructive, confirm | Clear cache | none | object{cleared} |
| `storage.file.list` | outer | stable | read | List files under a path | target:string | array{file} |
| `storage.file.read` | outer | stable | read | Read a file | target:string | object{content} |
| `storage.file.write` | outer | stable | write, confirm | Write a file | target:string, content:string | object{written} |
| `storage.file.delete` | outer | stable | destructive, confirm | Delete a file | target:string | object{deleted} |
| `storage.path.validate` | outer | stable | read | Validate a storage path | path:string | object{valid} |
| `storage.protected.read` | core | internal | protected, localonly, audit, direct_read_denied | Direct protected storage read (permanently denied) | target:string | never |

## lifecycle

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `lifecycle.plugin.load` | outer | stable | write, selfdeny | Load a plugin (self-management denied) | target:string | object{loaded} |
| `lifecycle.plugin.unload` | outer | stable | write, selfdeny | Unload a plugin (self-management denied) | target:string | object{unloaded} |
| `lifecycle.host.shutdown` | outer | stable | lifecycle, destructive, confirm, owner | Shut the host down as owner | target:string | object{shutdown} |
| `lifecycle.host.restart` | outer | stable | lifecycle, destructive, confirm, owner | Restart the host as owner | target:string | object{restart} |
| `lifecycle.deps.resolve` | outer | stable | read | Resolve plugin dependencies | target:string | object{dependencies} |
| `lifecycle.ready.check` | outer | stable | read | Check plugin readiness | target:string | object{ready} |
| `lifecycle.state.dump` | inner | beta | read, certified | Dump internal lifecycle state | none | object{state} |
| `lifecycle.self.manage` | outer | stable | destructive, confirm, selfdeny, deny_all | Lifecycle self-management (always denied) | target:string | never |

## firstrun

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `firstrun.state.read` | outer | stable | read | Read first-run wizard state | none | object{steps, finished} |
| `firstrun.step.add` | outer | stable | write, confirm | Add a first-run wizard step | id:string, required:bool | object{steps} |
| `firstrun.step.remove` | outer | stable | write, confirm | Remove a first-run wizard step | id:string | object{steps} |
| `firstrun.step.advance` | outer | stable | write | Advance to the next wizard step | none | object{step} |
| `firstrun.step.back` | outer | stable | write | Go back to the previous wizard step | none | object{step} |
| `firstrun.step.skip` | outer | stable | write, confirm | Skip an optional wizard step | id:string | object{skipped} |
| `firstrun.finish` | outer | stable | write, confirm | Finish the first-run wizard | none | object{finished} |
| `firstrun.reset` | outer | stable | destructive, confirm | Reset first-run state | none | object{reset} |

## popup

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `popup.registry.list` | outer | stable | read | List registered popups | none | array{popup} |
| `popup.open` | outer | stable | ui | Open a registered popup | target:string | object{open} |
| `popup.open_all` | outer | stable | ui | Open all registered popups | none | object{opened} |
| `popup.close` | outer | stable | ui | Close a popup with a close action | target:string, action:string | object{closed} |
| `popup.close_all` | outer | stable | ui | Close all open popups | none | object{closed} |
| `popup.force_close_all` | outer | stable | destructive, confirm | Force close every popup | none | object{closed} |
| `popup.state.read` | outer | stable | read | Read popup state and missing close paths | none | object{open, missing} |
| `popup.audit.read` | inner | beta | read, certified | Read the internal popup audit | none | object{events} |

## search

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `search.query` | outer | stable | read | Run a filtered search query | query:string, scope?:string | array{result} |
| `search.filter.add` | outer | stable | write | Add a search filter condition | dimension:string, op:string, value:string | object{filter} |
| `search.filter.remove` | outer | stable | write, confirm | Remove a search filter condition | id:string | object{removed} |
| `search.filter.toggle` | outer | stable | write | Enable or disable a search filter | id:string, enabled:bool | object{filter} |
| `search.exclude.edit` | outer | stable | write | Add or remove an exclude term | term:string, remove?:bool | object{excludes} |
| `search.history.read` | outer | stable | read | Read search history | none | array{term} |
| `search.history.clear` | outer | stable | destructive, confirm | Clear search history | none | object{cleared} |
| `search.scope.set` | outer | stable | write | Set search scope and sort order | scope:string, sort?:string | object{scope} |

## widget

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `widget.layout.read` | outer | stable | read | Read widget layout | none | object{slots, mode} |
| `widget.slot.add` | outer | stable | write | Add a widget slot | id:string, pinned:bool | object{slots} |
| `widget.slot.remove` | outer | stable | write, confirm | Remove a widget slot | id:string | object{slots} |
| `widget.slot.move` | outer | stable | write | Move a widget slot to an index | id:string, index:number | object{slots} |
| `widget.slot.pin` | outer | stable | write | Toggle widget slot pin state | id:string | object{pinned} |
| `widget.mode.set` | outer | stable | write, confirm | Set widget layout mode | mode:string | object{mode} |
| `widget.layout.reset` | outer | stable | destructive, confirm | Reset widget layout | none | object{reset} |
| `widget.layout.snapshot` | inner | beta | read, certified | Read the internal widget layout snapshot | none | object{layout} |

## studio

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `studio.entry.list` | outer | stable | read | List studio image entries | none | array{entry} |
| `studio.entry.add` | outer | stable | write | Add a studio image entry | id:string, format:string, path:string | object{entry} |
| `studio.entry.remove` | outer | stable | destructive, confirm | Remove a studio image entry | id:string | object{removed} |
| `studio.format.set` | outer | stable | write | Set a studio image format | id:string, format:string | object{format} |
| `studio.target_px.set` | outer | stable | write | Set a studio image target size | id:string, target_px:number | object{target_px} |
| `studio.fit.set` | outer | stable | write | Set a studio image fit flag | id:string, fit:bool | object{fit} |
| `studio.entry.export` | outer | stable | write | Export a studio image entry | id:string, path:string | object{path} |
| `studio.preset.apply` | outer | stable | write, confirm | Apply a studio preset | preset:string | object{applied} |

## consent

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `consent.state.read` | outer | stable | read | Read consent state | none | object{consent} |
| `consent.check` | outer | stable | read | Check whether consent is required | none | object{decision} |
| `consent.grant` | outer | stable | write, confirm, owner | Grant consent as owner | policy:string | object{granted} |
| `consent.decline` | outer | stable | write, confirm, owner | Decline consent as owner | none | object{declined} |
| `consent.revoke_all` | outer | stable | destructive, confirm, owner | Revoke all consent as owner | none | object{revoked} |
| `consent.policy.read` | outer | stable | read | Read the consent policy digest | none | object{digest} |
| `consent.popup.require` | outer | stable | write | Require consent popups to be registered | ids:array | object{registered} |
| `consent.audit.read` | inner | beta | read, certified | Read the internal consent audit | none | object{events} |

## region

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `region.status.read` | outer | stable | read | Read region status | none | object{region} |
| `region.detect` | outer | stable | read, network | Detect the current region | none | object{region} |
| `region.evaluate` | outer | stable | read | Evaluate region policy for an input | region?:string | object{outcome} |
| `region.policy.read` | outer | stable | read | Read the region policy | none | object{policy} |
| `region.offline.check` | outer | stable | read | Check whether offline account mode is restricted | none | object{restricted} |
| `region.diagnostic.read` | inner | beta | read, certified | Read the internal region diagnostic payload | none | object{diagnostic} |
| `region.cache.refresh` | outer | stable | write | Refresh the cached region decision | none | object{cached} |
| `region.override.set` | outer | stable | write, confirm, owner | Override the region decision as owner | region:string | object{region} |

## generator

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `generator.session.list` | outer | stable | read | List generator sessions | none | array{session} |
| `generator.session.create` | outer | stable | write | Create a generator session | id:string, kind:string, format:string, input:string | object{session} |
| `generator.session.remove` | outer | stable | destructive, confirm | Remove a generator session | id:string | object{removed} |
| `generator.session.input.set` | outer | stable | write | Set a generator session input | id:string, input:string | object{session} |
| `generator.session.run` | outer | stable | write, model | Run a generator session | id:string | object{result} |
| `generator.translation.add` | outer | stable | write | Add a generator translation entry | id:string, key:string, value:string | object{translation} |
| `generator.translation.remove` | outer | stable | write, confirm | Remove a generator translation entry | id:string, key:string | object{removed} |
| `generator.history.clear` | outer | stable | destructive, confirm | Clear generator input history | none | object{cleared} |

## integrity

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `integrity.verify` | outer | stable | read | Verify a software artifact against its baseline | target:string | object{outcome} |
| `integrity.baseline.read` | outer | stable | read | Read the integrity baseline | none | object{baseline} |
| `integrity.baseline.set` | outer | stable | write, confirm, owner | Set the integrity baseline as owner | digest:string | object{baseline} |
| `integrity.signature.verify` | outer | stable | read | Verify a signature over an artifact | target:string, signature:string | object{valid} |
| `integrity.drift.report` | outer | stable | read | Report integrity drift | none | object{drift} |
| `integrity.selfcheck.run` | outer | stable | write | Run an integrity self-check | none | object{selfcheck} |
| `integrity.policy.read` | outer | stable | read | Read the integrity policy | none | object{policy} |
| `integrity.audit.read` | inner | beta | read, certified | Read the internal integrity audit | none | object{events} |

## stats

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `stats.totals.read` | outer | stable | read | Read play-time totals | none | object{totals} |
| `stats.session.start` | outer | stable | write | Start a play session | instance:string | object{session_id} |
| `stats.session.end` | outer | stable | write | End a play session | session_id:number | object{outcome} |
| `stats.session.list` | outer | stable | read | List play sessions | none | array{session} |
| `stats.trend.read` | outer | stable | read | Read play-time trend | range?:string | array{point} |
| `stats.export` | outer | stable | write, confirm | Export play statistics | path:string | object{path} |
| `stats.reset` | outer | stable | destructive, confirm | Reset play statistics | none | object{reset} |
| `stats.aggregate.read` | inner | beta | read, certified | Read internal aggregated play statistics | none | object{aggregate} |

## extension

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `extension.slot.list` | outer | stable | read | List extension slots | none | array{slot} |
| `extension.slot.state` | outer | stable | read | Read one extension slot state | slot:string | object{state} |
| `extension.install.begin` | outer | stable | write, confirm | Begin an extension install request | slot:string | object{request} |
| `extension.install.accept` | outer | stable | write, confirm | Accept an extension install response | slot:string, response:object | object{decision} |
| `extension.gate.query` | outer | stable | read | Query a feature gate | key:string | object{enabled} |
| `extension.gate.evaluate` | outer | stable | read | Evaluate a feature gate input | key:string, context?:object | object{outcome} |
| `extension.auto_disable.read` | outer | stable | read | Read auto-disable state | none | object{disabled} |
| `extension.policy.read` | outer | stable | read | Read the extension policy | none | object{policy} |

## launch

| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |
| --- | --- | --- | --- | --- | --- | --- |
| `launch.progress.read` | outer | stable | read | Read launch progress | none | object{percent, phase} |
| `launch.phase.advance` | outer | stable | write | Advance the launch phase | phase:string | object{phase} |
| `launch.cancel` | outer | stable | write, confirm | Cancel an in-flight launch | none | object{cancelled} |
| `launch.fail` | outer | stable | write | Mark the launch as failed | reason:string | object{failed} |
| `launch.sequence.read` | outer | stable | read | Read the full launch phase sequence | none | object{sequence} |
| `launch.state.snapshot` | outer | stable | read | Read a launch state snapshot | none | object{state} |
| `launch.timeline.read` | inner | beta | read, certified | Read the internal launch timeline | none | object{timeline} |
| `launch.progress.reset` | outer | stable | destructive, confirm | Reset launch progress | none | object{reset} |

