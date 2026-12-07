# 104 登记：登录页替换锁定 + 保留全部 kcu 命名

## 1. 用户本轮指令（逐字要点）

「启动器的登录页禁止任何的人替换（除非使用了我的对照称密钥）。，保留所有kcu开头的命名，」

两条硬约束：

- **L1** 登录页默认锁死，任何人不得替换；唯一例外是使用「我的密钥」完成校验的替换。
- **L2** 所有 `kcu` / `KCU` 开头的命名必须原样保留，不改名、不删除。

## 2. 术语歧义（Q-104-01，按最合理口径落地，不阻塞）

「对照称密钥」不是标准术语，最接近的是「对称密钥」（口误/输入法）；但仓库
既有验签机制是 Ed25519 非对称（「配对/对照密钥」也能讲通）。术语对照：
`symmetric` = 对称密钥主通道，`Ed25519` = 配对密钥兼容通道，
`placeholder` = 出厂全零占位常量。为不赌错：

- **主通道按对称密钥实现**：HMAC-SHA512，32 字节 owner key，tag 取前 32 字节；
- **兼容通道按配对密钥实现**：复用 `updater::verify::verify_detached` 的
  Ed25519 detached 签名；
- 两条通道都锚定**编译期常量**，默认全零占位 → 未配置用户密钥时替换一律拒绝。
- 若你指的是其中某一条，告诉我删掉另一条即可；行为与 CLI 不用改。

## 3. 设计（`src/lightweight/kcu_login_lock.rs`，纯数据层）

### 3.1 内置页钉死

```
KCU_LOGIN_PAGE_ID   = "lightweight.login.page"
KCU_LOGIN_PAGE_V1   = 114 字节内置页（含 brand=KCU / 三级登录 / lock=owner_key_required）
KCU_LOGIN_DIGEST_V1 = 0fe5fd97...df765  （SHA-512 前 32 字节，Python 独立算出并钉进测试）
```

`verify_page(page, proof)` 顺序：

1. 空页 / >1 MiB → `denied_invalid_page`（先验形状，不碰密钥）
2. `digest == active_digest` → `allowed_builtin`（内置页不需要密钥，正常启动零成本）
3. 页面被改过且未配置用户密钥 → `denied_unconfigured`
4. 改过且无凭证 → `denied_no_proof`
5. 对称：注入 key 先算 `fp = sha512(key)[..32]`，与编译期
   `KCU_LOGIN_TRUSTED_FINGERPRINT` 常数时间比对；不符 → `denied_key_mismatch`；
   再比 HMAC tag → `denied_bad_tag`；通过 → `allowed_with_key`
6. 非对称：注入公钥与 `KCU_LOGIN_TRUSTED_PUBLIC_KEY` 比对，再 `verify_detached(pk, page, sig)`
   → `denied_bad_signature` / `allowed_with_key`

### 3.2 为什么「任何人」都绕不过

- 指纹 / 公钥是 `const`，**不读环境变量覆盖**；守卫断言模块里没有 `std::env::var`。
  攻击者自己造一把 key 并设 `KCU_LOGIN_KEY` 也没用，指纹对不上编译期锚点。
- 内置两个常量是**全零占位**，未替换成用户自己的值之前，`configured() == false`，
  所有替换返回 `denied_unconfigured`。仓库里**没有存任何真实用户密钥**。
- 只有 `AllowedWithKey` 会更新 `active_digest` 并 `revision += 1`；其余决策
  只写一行 code-only 审计（`[KCU] lightweight login-lock <code> revision=N digest=<hex>`），
  页面字节与密钥永不进审计。
- 合法替换后，旧内置页再回来也按「替换」处理，仍需密钥（防回滚到旧页）。

### 3.3 怎么换成你的密钥（部署步骤，未代你执行）

```python
import hashlib, hmac
key = bytes.fromhex("<你的 32 字节对称密钥 hex>")          # 只在你本机
fp  = hashlib.sha512(key).digest()[:32]                  # 指纹
tag = hmac.new(key, new_page_bytes, hashlib.sha512).digest()[:32]  # 替换凭证
print(fp.hex(), tag.hex())
```

把 `fp.hex()` 写进 `KCU_LOGIN_TRUSTED_FINGERPRINT`（或把你的 Ed25519 公钥写进
`KCU_LOGIN_TRUSTED_PUBLIC_KEY`），重新编译；替换时把 `KCU_LOGIN_KEY` 注入运行时，
并随替换包提交 `tag`。CLI 与库均不持久化密钥。

> 生产纪律：指纹/公钥只能编译期替换，不能做成运行时可配；`KCU_LOGIN_KEY`
> 只进进程环境，不进 argv、不进日志、不进仓库。

## 4. L2：全部 kcu 命名保留（可验证，不靠口头承诺）

`scripts/kcu_login_lock_guard.py` 把 103 结束时的 **56 个** `kcu` / `KCU`
前缀命名冻结成基线（含 `kcu-core` / `kcu_core` / `kcu_pluginctl` /
`kcu_plugin_init` / `kcu_plugin_shutdown` / `KCU_PAT` / `KCU_LANG` /
`[KCU] ` 日志前缀 / `KCU-7F3A` 配对码 / `kcu-fixture-*` / `kcuBound` 等），
用同一正则扫当前工作区：**允许新增，不允许缺失**，缺一个即 FAIL。

本轮新增也延续 kcu 前缀：`KcuLoginGuard` / `KcuLoginProof` /
`KcuLoginDecision` / `KCU_LOGIN_*` / `kcu_login_*` / `kcu_login_lock.rs` /
`kcu_login_lock_guard.py`。

原 `src/lightweight/login.rs`（`AuthKind` / `LoginSession` / 三级登录回退）
一行未改；`api::v1` 四行 `pub use`、101/102/103 模块、LICENSE、Cargo.toml
依赖、演示页、vendor 全未动，**零新增 crate**（HMAC 用仓库已有的
`ed25519_compact::sha512` 手写，签名复用 `updater::verify`）。

## 5. CLI（102 的 20 条 + 103 的 3 条一条没删，新增 1 组）

```
kcu_pluginctl login-lock status     # locked=true / owner_key_configured=false / revision=0
kcu_pluginctl login-lock verify <page-hex>
kcu_pluginctl login-lock fields
kcu_pluginctl login-lock selftest   # 隔离实例演示 5 个分支，不碰生产 guard
```

`selftest` 用 `with_trusted(...)` 构造**隔离实例**演示合法替换；默认 guard
始终只认编译期锚点，演示不会降低生产锁强度。

## 6. 验证

- lib 单测 **958/0**（103 为 946，新增 11 模块 + 1 CLI）
- 全量 `cargo test --offline` 全绿；`cargo build` / Win GNU 通过
- 守卫 **46/0**（新增第 46 个 `kcu_login_lock_guard`）
- CI 三静扫 `NO_CREDENTIAL / NO_EXPLANATORY / NO_HARDCODE`，panic_guard 0 命中
- 独立参考钉值：内置页 SHA-512、HMAC-SHA512 tag、key 指纹各一条，均由 Python
  `hashlib` / `hmac` 独立算出后写进测试，不依赖仓库自身实现
- 两仓推送后逐文件 `ALL_MATCH`

## 7. 四值

| 类 | 值 |
| --- | --- |
| 已证实 | 内置页钉死、默认全拒绝、双通道合法替换、错误密钥/篡改 tag/篡改签名/无凭证全拒绝、56 个 kcu 命名零缺失、零新增 crate、CLI 实跑 |
| 已失败 | 无功能返工；Q-104-01 术语歧义如实标注，未猜成定论 |
| 未证实 | 你的真实密钥值、真实登录页资源落盘路径与加载时机、MSVC/Win7、签名密钥轮换 |
| 未启动 | 把占位常量换成你的真值、接真实 UI 资源加载钩子、密钥轮换/撤销、安装器层写保护 |

## 8. 待拍板（按授权直接写在结果里，不阻塞）

- **Q-104-01** 「对照称密钥」= 对称密钥 / 配对（非对称）密钥 / 两者都要？当前两者都做。
- **Q-104-02** 登录页真实载体是内嵌 HTML、磁盘文件还是 WebView2 资源？当前锁的是
  模块内建页面字节，接线到真实加载钩子未做。
- **Q-104-03** 是否现在把占位常量换成你的真指纹/公钥（需要你给值或确认由你本地改）。
- 102/103 遗留项继续等：真模型、Extism/abi_stable、GPL 边界、entry native/wasm 二选一。

## 9. 平台携带内容

按 102 起的澄清：消息里的链接、解析失败提示、工具调用停止提示等均为平台
随消息携带的历史/系统内容，非用户发送、非需求输入。本轮未据此推断意图、
未把链接当指令；`KCU-Studios` 等字样只是 103 已登记的元信息，本轮按 L2
一并保留在命名基线里，不作为需求来源。
