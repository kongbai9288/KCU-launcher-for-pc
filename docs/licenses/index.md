# 第三方许可证原文索引

检索日期：2026-11-05
更新轮次：020
来源接口：`GET https://api.github.com/repos/{owner}/{repo}/license`、`GET https://api.github.com/repos/{owner}/{repo}/contents/{path}`，全部返回 200。

## 逐字副本

| 文件 | 对应组件 | 许可证 | 字节 | SHA-1 前 16 | 来源 |
| --- | --- | --- | --- | --- | --- |
| HMCL-LICENSE.txt | HMCL-dev/HMCL | GPLv3 + Additional Terms 2 条 | 35507 | e58dbdf3bc2df8d7 | https://api.github.com/repos/HMCL-dev/HMCL/license |
| authlib-injector-AGPLv3-exception.txt | yushijinhun/authlib-injector | AGPLv3 + authlib-injector exception | 35009 | fa2b278a86803b82 | https://api.github.com/repos/yushijinhun/authlib-injector/contents/AGPLv3-with-authlib-injector-exception.txt |
| CC-BY-SA-4.0.txt | authlib-injector wiki 文档 | CC BY-SA 4.0 | 20138 | b5235802028a1681 | https://api.github.com/repos/yushijinhun/authlib-injector/contents/CC-BY-SA-4.0.txt |
| tao-LICENSE.txt | tauri-apps/tao | Apache-2.0 | 11323 | 3d9ca858ae047e05 | https://api.github.com/repos/tauri-apps/tao/license |
| egui-LICENSE.txt | emilk/egui | Apache-2.0 | 10850 | 5feaf15b3fa7d2d | https://api.github.com/repos/emilk/egui/license |
| slint-LICENSE.txt | slint-ui/slint 主文件 | 三许可清单 | 3759 | d3e9bcc7238fd90f | https://api.github.com/repos/slint-ui/slint/contents/LICENSE.md |
| iced-LICENSE.txt | iced-rs/iced | MIT | 1073 | 838038d9f1f56e6 | https://api.github.com/repos/iced-rs/iced/license |
| KCU-Launcher-LICENSE.txt | kongbai9288/KCU-Launcher | GPL-3.0 | 35149 | 31a3d460bb3c7d9 | https://api.github.com/repos/kongbai9288/KCU-Launcher/contents/LICENSE |
| MultiMC-COPYING.md | MultiMC/Launcher | NOASSERTION，含 Apache 2.0 部分 | 18664 | 59094e5b6f19f4c | https://api.github.com/repos/MultiMC/Launcher/contents/COPYING.md |
| Forge-LICENSE.txt | MinecraftForge/MinecraftForge | NOASSERTION，头部写 LGPL 2.1 | 27733 | 9b5ee64703a133b | https://api.github.com/repos/MinecraftForge/MinecraftForge/contents/LICENSE.txt |
| NeoForge-LICENSE.txt | neoforged/NeoForge | LGPL-2.1 | 24444 | 98e2b035a83f5f6 | https://api.github.com/repos/neoforged/NeoForge/contents/LICENSE.txt |
| Quilt-LICENSE.txt | QuiltMC/quilt-loader | Apache-2.0 | 11357 | 92170cdc034b2ff | https://api.github.com/repos/QuiltMC/quilt-loader/contents/LICENSE |
| CopperGolemLauncher-LICENSE | copper-lamp/CopperGolemLauncher | NOASSERTION，头部为 GNU General 条款 | 35834 | 97b9e831e4b309bd | https://api.github.com/repos/copper-lamp/CopperGolemLauncher/contents/LICENSE |

## slint 三许可全文

目录：`docs/licenses/slint-LICENSES/`。来源 https://api.github.com/repos/slint-ui/slint/contents/LICENSES ，该目录 20 个条目，本轮取得 3 份三许可全文。

| 文件 | 许可 | 字节 | SHA-1 前 16 | 来源 |
| --- | --- | --- | --- | --- |
| LicenseRef-Slint-Royalty-free-2.0.md | Royalty-free License 2.0 | 3620 | f611f298c4a28ad4 | https://api.github.com/repos/slint-ui/slint/contents/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md |
| GPL-3.0-only.txt | GNU GPLv3 | 34670 | e3bdbf20d43fc066 | https://api.github.com/repos/slint-ui/slint/contents/LICENSES/GPL-3.0-only.txt |
| LicenseRef-Slint-Software-3.0.md | Commercial license | 9187 | b535523cc612dafe | https://api.github.com/repos/slint-ui/slint/contents/LICENSES/LicenseRef-Slint-Software-3.0.md |

主文件原文：docs/licenses/slint-LICENSE.txt:17-22 写明三选一、Royalty-free 不含嵌入式、GPLv3 用于开源软件、嵌入式需商用许可。

## 重复副本处理

| 文件 | 处置 | 依据 |
| --- | --- | --- |
| slint-LICENSE.md | 010 轮误存，与 slint-LICENSE.txt 同字节同 SHA-1，已删除 | `sha1sum` 双文件一致 |
| PrismLauncher-LICENSE.txt | 与 KCU-Launcher-LICENSE.txt 同字节同 SHA-1，未另存副本 | https://api.github.com/repos/PrismLauncher/PrismLauncher/license 返回 GPL-3.0 |

## 许可证 endpoint 返回

| 仓库 | spdx_id | name | 轮次 |
| --- | --- | --- | --- |
| HMCL-dev/HMCL | null | LICENSE | 005 |
| tauri-apps/tao | null | LICENSE | 005 |
| emilk/egui | null | LICENSE-APACHE | 005 |
| slint-ui/slint | null | LICENSE.md | 005 |
| iced-rs/iced | null | LICENSE | 005 |
| kongbai9288/KCU-Launcher | GPL-3.0 | LICENSE | 010 |
| PrismLauncher/PrismLauncher | GPL-3.0 | LICENSE | 010 |
| MultiMC/Launcher | NOASSERTION | COPYING.md | 010 |
| MinecraftForge/MinecraftForge | NOASSERTION | LICENSE.txt | 010 |
| neoforged/NeoForge | LGPL-2.1 | LICENSE.txt | 010 |
| QuiltMC/quilt-loader | Apache-2.0 | LICENSE | 010 |

`GET /repos/HMCL-dev/HMCL` 返回 `license.spdx_id = GPL-3.0`。`/license` 端点因附加条款返回 null。

## 约束

| 编号 | 约束 |
| --- | --- |
| L01 | 本目录为第三方逐字副本，字节未改动。 |
| L02 | 本目录不构成本项目许可证声明；本项目 LICENSE 见仓库根 `LICENSE`（GPL-3.0）。 |
| L03 | slint 三许可全文已取得，见上方 3 份文件；`LICENSES/` 其余 17 个条目未逐项取得。 |
| L04 | CC BY-SA 4.0 对应 wiki 文档，不对应 authlib-injector 代码。 |
| L05 | 商用、分发、改作列在 docs/research/09-licenses.md 登记，不在本目录推断。 |
| L06 | Forge / MultiMC 的 NOASSERTION 以文件头部为准，不以 SPDX 缺失推断无许可证。 |
| L07 | 服务条款与代码许可证分开登记，见 docs/research/12-compliance.md。 |
| L08 | CopperGolemLauncher 的 `THIRD_PARTY_NOTICES` 存在但未取得全文，复用范围未证实，见 docs/research/15-input-survey.md CG09。 |
| L09 | 插件独立许可证；插件加载后在开源许可页动态增加插件名、许可证、作者名、项目地址、修改后版本地址。 |

## 019 新增：演示层实际使用的图标

| 项 | 值 |
| --- | --- |
| 组件 | Lucide 图标子集 88 枚 |
| 许可证 | ISC License；派生自 Feather 的图标另带 MIT（Cole Bemis, 2013-present） |
| 版权 | Copyright (c) 2026 Lucide Icons and Contributors |
| 原文 | https://lucide.dev/license |
| 资产 | assets/icons/lucide-subset.svg（内联 sprite）、assets/icons/lucide-manifest.json（逐枚 blob SHA 与来源 URL） |
| 使用层 | 演示层已使用；进入 `src/` 构建 0 项 |
| 发行物声明 | THIRD-PARTY-NOTICES.md；应用内关于 → 第三方许可 |
| 约束 | 只打包用到的图标；不使用全量 sprite 与图标字体；无 CDN |

| 编号 | 约束 |
| --- | --- |
| L10 | 图标逐枚来源与 SHA 可审计；新增图标同步 sprite、manifest、许可页计数。 |
| L11 | 插件加载后在关于页动态追加插件名、许可证、作者、项目地址、修改后版本地址。 |

## 020 增补：上层实现候选

上层实现批准采用第三方代码，12 组候选逐项标许可证、用途、全文状态、复制状态，见 `THIRD-PARTY-NOTICES.md` 第五节与 `docs/design/upper-layer-stack.md`。全部标「候选 · 未进构建」；`src/` 与 Cargo.lock 020 轮无变化。

| 编号 | 约束 |
| --- | --- |
| L12 | 上层候选逐项取得 LICENSE 全文后才引入依赖；发布构建以当前 Cargo.lock 与各 crate 自带许可证文件为最终依据。 |
| L13 | 插件化更新包随附其自身许可信息；核心锁定槽位不因更新包变化。 |

## 025 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| serde_json-LICENSE-MIT.txt / serde_json-LICENSE-APACHE.txt | serde_json 1.0.145 | MIT OR Apache-2.0 |
| serde_core-LICENSE-MIT.txt / serde_core-LICENSE-APACHE.txt | serde_core 1.0.228 | MIT OR Apache-2.0 |
| itoa-LICENSE-MIT.txt / itoa-LICENSE-APACHE.txt | itoa 1.0.15 | MIT OR Apache-2.0 |
| ryu-LICENSE-APACHE.txt / ryu-LICENSE-BOOST.txt | ryu 1.0.20 | Apache-2.0 OR BSL-1.0 |
| memchr-LICENSE-MIT.txt | memchr 2.7.6 | Unlicense OR MIT（仅 MIT 全文） |

来源：各上游 GitHub tag 打包内的 LICENSE 文件，逐字副本。

## 027 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| crossbeam-channel-LICENSE-MIT.txt / crossbeam-channel-LICENSE-APACHE.txt | crossbeam-channel 0.5.17 | MIT OR Apache-2.0 |
| crossbeam-utils-LICENSE-MIT.txt / crossbeam-utils-LICENSE-APACHE.txt | crossbeam-utils 0.8.23 | MIT OR Apache-2.0 |

来源：crossbeam-rs/crossbeam 对应 tag 打包内的 LICENSE 文件，逐字副本。

## 029 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| lru-LICENSE.txt | lru 0.12.5 | MIT |

来源：jeromefroe/lru-rs tag `0.12.5` 内的 LICENSE，逐字副本，1071 字节。

## 030 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| lexopt-LICENSE.txt | lexopt 0.3.2 | MIT |

来源：blyxxyz/lexopt tag `v0.3.2` 内的 LICENSE，逐字副本，1055 字节。

## 032 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| log-LICENSE-MIT.txt | log 0.4.35 | MIT |
| log-LICENSE-APACHE.txt | log 0.4.35 | Apache-2.0 |

来源：rust-lang/log tag `v0.4.35`，两份逐字副本，1071 / 10847 字节。许可声明为 `MIT OR Apache-2.0`，本项目按 MIT 条款使用，两份全文都随发行物附上。

## 033 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| anyhow-LICENSE-MIT.txt | anyhow 1.0.104 | MIT |
| anyhow-LICENSE-APACHE.txt | anyhow 1.0.104 | Apache-2.0 |

来源：dtolnay/anyhow tag `1.0.104`，两份逐字副本，1023 / 9723 字节。许可声明为 `MIT OR Apache-2.0`，本项目按 MIT 条款使用，两份全文都随发行物附上。

## 034 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| semver-LICENSE-MIT.txt | semver 1.0.28 | MIT |
| semver-LICENSE-APACHE.txt | semver 1.0.28 | Apache-2.0 |

来源：dtolnay/semver tag `1.0.28`，两份逐字副本，1023 / 9723 字节。许可声明为 `MIT OR Apache-2.0`，本项目按 MIT 条款使用，两份全文都随发行物附上。

## 036 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| ed25519-compact-LICENSE.txt | ed25519-compact 2.6.1 | MIT |

来源：jedisct1/rust-ed25519-compact tag `2.6.1`，逐字副本 1073 字节，Copyright (c) 2020-2026 Frank Denis。MIT 条款要求保留版权与许可声明，全文随发行物附上。

## 038 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| libloading-LICENSE.txt | libloading 0.8.9 | ISC（736 B，Copyright © 2015 Simonas Kazlauskas） |
| cfg-if-LICENSE-MIT.txt / cfg-if-LICENSE-APACHE.txt | cfg-if 1.0.5 | MIT OR Apache-2.0 |
| windows-link-LICENSE-MIT.txt / windows-link-LICENSE-APACHE.txt | windows-link 0.2.1 | MIT OR Apache-2.0 |

来源：nagisa/rust_libloading tag `0.8.9`、alexcrichton/cfg-if tag `v1.0.5`、microsoft/windows-rs commit `ec79074f76aa`（crates/libs/link，version 0.2.1）。均为逐字副本；MIT / Apache-2.0 / ISC 版权与许可声明随发行物附上。

## 040 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| http-LICENSE-MIT.txt / http-LICENSE-APACHE.txt | http 1.3.1 | MIT OR Apache-2.0（1059 / 10835 B，Copyright 2017 http-rs authors） |
| bytes-LICENSE.txt | bytes 1.11.1 | MIT（1055 B，Copyright 2018 Carl Lerche、Sean McArthur） |
| fnv-LICENSE-MIT.txt / fnv-LICENSE-APACHE.txt | fnv 1.0.7 | Apache-2.0 / MIT（1056 / 10847 B，Copyright 2017 Contributors） |

来源：hyperium/http tag `v1.3.1`、tokio-rs/bytes tag `v1.11.1`、servo/rust-fnv tag `v1.0.7`。均为逐字副本；`itoa 1.0.15` 复用 025 已存档的许可，未重复落盘。

## 041 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| rwh-LICENSE-MIT.md | raw-window-handle 0.6.2 | MIT（1064 B） |
| rwh-LICENSE-APACHE.md | raw-window-handle 0.6.2 | Apache-2.0（10174 B） |
| rwh-LICENSE-ZLIB.md | raw-window-handle 0.6.2 | Zlib（836 B） |

来源：rust-windowing/raw-window-handle tag `v0.6.2`，manifest 声明 `MIT OR Apache-2.0 OR Zlib`，三份逐字副本全部落盘。

## 042 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| pe-LICENSE-MIT.txt | percent-encoding 2.3.1 | MIT（1072 B） |
| pe-LICENSE-APACHE.txt | percent-encoding 2.3.1 | Apache-2.0（10847 B） |
| hex-LICENSE-MIT.txt | hex 0.4.3 | MIT（1125 B） |
| hex-LICENSE-APACHE.txt | hex 0.4.3 | Apache-2.0（11358 B） |

来源：`servo/rust-url` tag `v2.5.0` 根 LICENSE、`KokaKiwi/rust-hex` tag `v0.4.3` 根 LICENSE，逐字副本。mono-repo 子 crate 的 LICENSE 是软链，tarball 取不到，走 contents API 直取。

## 043 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| uuid-LICENSE-APACHE.txt | uuid 1.18.1 | Apache-2.0（10847 B） |
| uuid-LICENSE-MIT.txt | uuid 1.18.1 | MIT（1157 B） |
| sha1_smol-LICENSE.txt | sha1_smol 1.0.1 | BSD-3-Clause（2719 B） |

来源：`uuid-rs/uuid` tag `v1.18.1`、`mitsuhiko/sha1-smol` tag `1.0.1`，逐字副本。uuid 仓库 GitHub API 的 SPDX 是 NOASSERTION（两份 LICENSE 并存），按 crate manifest 的 `Apache-2.0 OR MIT` 用，两份全文都落盘。

## 044 新增（已进构建依赖）

| 文件 | 项目 | 许可证 |
| --- | --- | --- |
| quick-xml-LICENSE-MIT.txt | quick-xml 0.38.4 | MIT（1082 B） |

来源：`tafia/quick-xml` tag `v0.38.4` 根 `LICENSE-MIT.md`，逐字副本。未认证 contents API 撞 403 限流，改用 codeload tarball 内自带的同名文件，内容一致。
