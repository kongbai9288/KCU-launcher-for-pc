#!/usr/bin/env python3
"""
KCU Launcher REST API — 边缘区与权限系统扩展
=============================================

在基础 API 之上新增：
1. 安卓式细权限系统 — 权限目录/Manifest/运行时请求/审计
2. 边缘区 — 网关/设备发现/跨设备同步/边缘缓存

署名: GLM
许可: GPL-3.0
"""

import time
import uuid
from collections import defaultdict, deque
from typing import Any, Optional

from fastapi import FastAPI, Request, HTTPException, Depends
from fastapi.responses import JSONResponse
from pydantic import BaseModel

# ============================================================
# 信封系统
# ============================================================

NAMESPACE_OID = uuid.UUID("6ba7b812-9dad-11d1-80b4-00c04fd430c8")

def derive_id(name: str) -> str:
    return str(uuid.uuid5(NAMESPACE_OID, name))

def make_envelope(target: str, data: Any = None, error: Optional[str] = None) -> dict:
    return {
        "request_id": derive_id(f"kcu/{time.time_ns()}/{target}"),
        "kind": "Response",
        "target": target,
        "data": data,
        "error": error,
    }

# ============================================================
# 权限目录（静态定义）
# ============================================================

PERMISSION_LEVELS = {
    "normal": "安装时自动授予，不涉及敏感数据",
    "dangerous": "涉及敏感数据/操作，运行时需用户确认",
    "signature": "仅签名匹配的插件可获得",
    "special": "仅 Owner 可授予",
}

PERMISSION_GROUPS = ["network", "storage", "instance", "plugin", "config", "ai", "system", "credential", "world", "lan"]

PERMISSION_CATALOG = [
    # Network
    {"id": "perm.network.download", "name": "下载文件", "desc": "创建和管理下载任务", "level": "dangerous", "group": "network", "apis": ["download.create", "download.cancel"]},
    {"id": "perm.network.read", "name": "查看下载历史", "desc": "查看下载历史和进度", "level": "normal", "group": "network", "apis": ["download.history", "download.read"]},
    {"id": "perm.network.update", "name": "检查和安装更新", "desc": "检查更新和应用更新包", "level": "dangerous", "group": "network", "apis": ["update.check", "update.apply"]},
    {"id": "perm.network.update_policy", "name": "修改更新策略", "desc": "修改自动更新策略", "level": "special", "group": "network", "apis": ["update.policy", "update.policy.set"]},
    # Storage
    {"id": "perm.storage.read", "name": "读取存储", "desc": "读取实例文件和模组", "level": "dangerous", "group": "storage", "apis": ["instance.read", "instance.list"]},
    {"id": "perm.storage.write", "name": "写入存储", "desc": "创建和修改实例文件", "level": "dangerous", "group": "storage", "apis": ["instance.create", "instance.update"]},
    {"id": "perm.storage.delete", "name": "删除文件", "desc": "删除实例和模组", "level": "special", "group": "storage", "apis": ["instance.delete"]},
    # Instance
    {"id": "perm.instance.launch", "name": "启动实例", "desc": "启动和停止游戏实例", "level": "dangerous", "group": "instance", "apis": ["instance.launch", "instance.stop"]},
    {"id": "perm.instance.rollback", "name": "回滚实例", "desc": "回滚实例到之前版本", "level": "special", "group": "instance", "apis": ["instance.rollback"]},
    # Plugin
    {"id": "perm.plugin.read", "name": "查看插件", "desc": "查看已加载插件和API目录", "level": "normal", "group": "plugin", "apis": ["plugin.list", "plugin.read"]},
    {"id": "perm.plugin.load", "name": "加载插件", "desc": "加载新插件", "level": "dangerous", "group": "plugin", "apis": ["plugin.load"]},
    {"id": "perm.plugin.unload", "name": "卸载插件", "desc": "卸载已加载插件", "level": "dangerous", "group": "plugin", "apis": ["plugin.unload"]},
    {"id": "perm.plugin.invoke", "name": "调用插件API", "desc": "调用其他插件的API", "level": "dangerous", "group": "plugin", "apis": ["plugin.invoke"]},
    {"id": "perm.plugin.certify", "name": "认证插件", "desc": "认证（签名）插件", "level": "special", "group": "plugin", "apis": ["plugin.certify"]},
    {"id": "perm.plugin.manage", "name": "插件管理（签名）", "desc": "管理插件生命周期（仅签名匹配）", "level": "signature", "group": "plugin", "apis": ["plugin.load", "plugin.unload"]},
    # Config
    {"id": "perm.config.read", "name": "读取配置", "desc": "读取启动器配置", "level": "normal", "group": "config", "apis": ["config.read", "config.appearance"]},
    {"id": "perm.config.write", "name": "修改配置", "desc": "修改启动器配置", "level": "special", "group": "config", "apis": ["config.write"]},
    # AI
    {"id": "perm.ai.chat", "name": "AI对话", "desc": "使用AI对话功能", "level": "dangerous", "group": "ai", "apis": ["ai.chat"]},
    {"id": "perm.ai.session", "name": "管理AI会话", "desc": "创建和删除AI会话", "level": "normal", "group": "ai", "apis": ["ai.sessions", "ai.session.create"]},
    # System
    {"id": "perm.system.read", "name": "查看系统信息", "desc": "查看系统信息和统计", "level": "normal", "group": "system", "apis": ["system.info", "system.health"]},
    {"id": "perm.system.diagnostics", "name": "查看诊断信息", "desc": "查看系统诊断信息", "level": "dangerous", "group": "system", "apis": ["system.diagnostics"]},
    {"id": "perm.system.shutdown", "name": "关闭启动器", "desc": "关闭启动器进程", "level": "special", "group": "system", "apis": ["system.shutdown"]},
    {"id": "perm.system.search", "name": "搜索", "desc": "全局搜索", "level": "normal", "group": "system", "apis": ["search.query"]},
    {"id": "perm.system.notice", "name": "通知", "desc": "查看和标记通知", "level": "normal", "group": "system", "apis": ["notice.list", "notice.read"]},
    # Credential
    {"id": "perm.credential.use", "name": "使用凭证", "desc": "抽象使用凭证（不出域）", "level": "dangerous", "group": "credential", "apis": ["auth.use_credential"]},
    {"id": "perm.credential.manage", "name": "管理凭证", "desc": "签发和撤销Token", "level": "special", "group": "credential", "apis": ["auth.consent"]},
    {"id": "perm.credential.read_token", "name": "读取凭证文件（永久拒绝）", "desc": "直接读取凭证文件—永久拒绝", "level": "signature", "group": "credential", "apis": ["auth.read_token_file"]},
    # World
    {"id": "perm.world.read", "name": "查看世界项目", "desc": "查看世界编辑器项目", "level": "normal", "group": "world", "apis": ["world.list", "world.read"]},
    {"id": "perm.world.write", "name": "编辑世界项目", "desc": "创建和修改世界项目", "level": "dangerous", "group": "world", "apis": ["world.create", "world.update"]},
    {"id": "perm.world.delete", "name": "删除世界项目", "desc": "删除世界项目", "level": "special", "group": "world", "apis": ["world.delete"]},
    # LAN
    {"id": "perm.lan.discover", "name": "发现设备", "desc": "在局域网中发现设备", "level": "normal", "group": "lan", "apis": ["lan.discover", "lan.devices"]},
    {"id": "perm.lan.pair", "name": "配对设备", "desc": "与局域网设备配对", "level": "dangerous", "group": "lan", "apis": ["lan.pair"]},
    {"id": "perm.lan.transfer", "name": "传输数据", "desc": "在配对设备间传输数据", "level": "dangerous", "group": "lan", "apis": ["lan.transfer"]},
    {"id": "perm.lan.edge_proxy", "name": "边缘代理", "desc": "作为边缘节点代理API请求", "level": "special", "group": "lan", "apis": ["edge.proxy", "edge.sync"]},
]

# 按索引快速查找
PERM_BY_ID = {p["id"]: p for p in PERMISSION_CATALOG}
PERM_BY_API = defaultdict(list)
for p in PERMISSION_CATALOG:
    for api in p["apis"]:
        PERM_BY_API[api].append(p)

# ============================================================
# 权限运行时状态
# ============================================================

# (plugin_id, perm_id) -> "granted" | "denied" | "pending"
_perm_grants: dict[tuple, str] = {}
# request_id -> {plugin_id, perm_id, issued_at}
_perm_pending: dict[str, dict] = {}
# (plugin_id, perm_id) -> True (dont_ask_again)
_perm_dont_ask: dict[tuple, bool] = {}
# plugin_id -> manifest dict
_perm_manifests: dict[str, dict] = {}
# 审计日志
_perm_audit: list[dict] = []
_audit_seq = 0

# ============================================================
# 边缘区状态
# ============================================================

# 已配对设备
_edge_devices: dict[str, dict] = {}
_edge_pairing_codes: dict[str, dict] = {}
# 网关配置
_edge_config = {"enabled": True, "port": 9877, "rate_limit": 30}
# 设备速率窗口
_edge_rate: dict[str, deque] = defaultdict(lambda: deque(maxlen=100))
# 网关黑名单
EDGE_BLACKLIST = [
    "auth.read_token_file", "auth.use_credential", "auth.consent",
    "storage.protected.read", "system.shutdown", "system.diagnostics",
    "config.write", "config.appearance.set", "update.apply", "update.policy.set",
    "plugin.certify", "plugin.load", "plugin.unload",
]
# 同步会话
_sync_sessions: dict[str, dict] = {}
# 边缘缓存
_edge_cache: dict[str, dict] = {}


def audit_log(action, plugin_id, perm_id, api_target=None, result="", actor="system"):
    global _audit_seq
    _audit_seq += 1
    _perm_audit.append({
        "seq": _audit_seq,
        "timestamp": int(time.time()),
        "action": action,
        "plugin_id": plugin_id,
        "permission_id": perm_id,
        "api_target": api_target,
        "result": result,
        "actor": actor,
    })


# ============================================================
# FastAPI 应用
# ============================================================

app = FastAPI(
    title="KCU Launcher REST API — 边缘区与权限扩展",
    version="0.1.0",
    description="KCU Launcher for PC — REST API Server (Edge Zone + Fine-grained Permissions)\n\n署名: GLM\n许可: GPL-3.0",
)


@app.exception_handler(HTTPException)
async def handler(request: Request, exc: HTTPException):
    if isinstance(exc.detail, dict):
        return JSONResponse(status_code=exc.status_code, content=exc.detail)
    return JSONResponse(status_code=exc.status_code, content=make_envelope("error", error=str(exc.detail)))


# ============================================================
# 权限目录 API
# ============================================================

@app.get("/api/v1/permissions/catalog")
async def perm_catalog():
    """获取完整权限目录"""
    levels = {}
    for p in PERMISSION_CATALOG:
        levels.setdefault(p["level"], 0)
        levels[p["level"]] += 1
    groups = {}
    for p in PERMISSION_CATALOG:
        groups.setdefault(p["group"], 0)
        groups[p["group"]] += 1
    return make_envelope("permission.catalog", data={
        "total": len(PERMISSION_CATALOG),
        "levels": levels,
        "groups": groups,
        "permissions": PERMISSION_CATALOG,
    })


@app.get("/api/v1/permissions/groups")
async def perm_groups():
    """获取权限组列表"""
    groups_data = []
    for g in PERMISSION_GROUPS:
        perms = [p for p in PERMISSION_CATALOG if p["group"] == g]
        groups_data.append({
            "group": g,
            "count": len(perms),
            "permissions": [p["id"] for p in perms],
        })
    return make_envelope("permission.groups", data={"groups": groups_data, "count": len(groups_data)})


@app.get("/api/v1/permissions/detail/{perm_id}")
async def perm_detail(perm_id: str):
    """获取单个权限详情"""
    p = PERM_BY_ID.get(perm_id)
    if not p:
        return make_envelope("permission.read", error="not_found")
    return make_envelope("permission.read", data=p)


# ============================================================
# 权限 Manifest API
# ============================================================

@app.post("/api/v1/permissions/manifest/register")
async def perm_manifest_register(request: Request):
    """注册插件权限 Manifest"""
    body = await request.json()
    plugin_id = body.get("plugin_id", "")
    plugin_version = body.get("plugin_version", "0.0.0")
    entries = body.get("entries", [])
    signature = body.get("signature_fingerprint")

    if not plugin_id:
        return make_envelope("permission.manifest.register", error="bad_request")

    # 校验权限存在性
    auto_granted = []
    needs_request = []
    valid_entries = []

    for entry in entries:
        perm_id = entry.get("permission_id", "")
        if perm_id not in PERM_BY_ID:
            return make_envelope("permission.manifest.register", error=f"unknown_permission:{perm_id}")
        defn = PERM_BY_ID[perm_id]
        valid_entries.append(entry)

        if defn["level"] == "normal":
            _perm_grants[(plugin_id, perm_id)] = "granted"
            auto_granted.append(perm_id)
        elif defn["level"] == "signature" and signature:
            _perm_grants[(plugin_id, perm_id)] = "granted"
            auto_granted.append(perm_id)
        else:
            needs_request.append({"permission_id": perm_id, "level": defn["level"]})

    _perm_manifests[plugin_id] = {
        "plugin_id": plugin_id,
        "plugin_version": plugin_version,
        "entries": valid_entries,
        "signature_fingerprint": signature,
    }

    audit_log("register", plugin_id, "-", None, "registered", "system")

    return make_envelope("permission.manifest.register", data={
        "plugin_id": plugin_id,
        "auto_granted": auto_granted,
        "needs_request": needs_request,
        "total_declared": len(valid_entries),
    })


@app.get("/api/v1/permissions/manifest/{plugin_id}")
async def perm_manifest_get(plugin_id: str):
    """获取插件 Manifest"""
    m = _perm_manifests.get(plugin_id)
    if not m:
        return make_envelope("permission.manifest.read", error="not_found")
    return make_envelope("permission.manifest.read", data=m)


# ============================================================
# 运行时权限 API
# ============================================================

@app.post("/api/v1/permissions/request")
async def perm_request(request: Request):
    """请求权限（运行时，对齐 Android requestPermissions）"""
    body = await request.json()
    plugin_id = body.get("plugin_id", "")
    permission_id = body.get("permission_id", "")

    if permission_id not in PERM_BY_ID:
        return make_envelope("permission.request", error="unknown_permission")

    # 检查是否声明
    manifest = _perm_manifests.get(plugin_id)
    if not manifest or not any(e["permission_id"] == permission_id for e in manifest["entries"]):
        return make_envelope("permission.request", data={"result": "not_declared"})

    defn = PERM_BY_ID[permission_id]
    key = (plugin_id, permission_id)

    # 已授予
    if _perm_grants.get(key) == "granted":
        return make_envelope("permission.request", data={"result": "already_granted"})

    # 被拒绝过且选了"不再询问"
    if _perm_grants.get(key) == "denied" and _perm_dont_ask.get(key, False):
        return make_envelope("permission.request", data={"result": "previously_denied"})

    level = defn["level"]
    if level == "normal":
        _perm_grants[key] = "granted"
        return make_envelope("permission.request", data={"result": "auto_granted"})
    elif level == "signature":
        return make_envelope("permission.request", data={"result": "signature_mismatch"})
    elif level == "special":
        return make_envelope("permission.request", data={"result": "owner_required"})

    # Dangerous: 创建待处理请求
    request_id = derive_id(f"perm_req/{plugin_id}/{permission_id}/{time.time_ns()}")
    _perm_pending[request_id] = {
        "plugin_id": plugin_id,
        "permission_id": permission_id,
        "issued_at": time.time(),
    }
    _perm_grants[key] = "pending"

    audit_log("request", plugin_id, permission_id, None, "needs_user_confirm", "system")

    return make_envelope("permission.request", data={
        "result": "needs_user_confirm",
        "request_id": request_id,
        "permission_name": defn["name"],
        "rationale": defn["desc"],
        "group": defn["group"],
    })


@app.post("/api/v1/permissions/respond")
async def perm_respond(request: Request):
    """用户响应权限请求"""
    body = await request.json()
    request_id = body.get("request_id", "")
    granted = body.get("granted", False)
    dont_ask_again = body.get("dont_ask_again", False)

    req = _perm_pending.pop(request_id, None)
    if not req:
        return make_envelope("permission.respond", error="invalid_request_id")

    # 检查超时
    if time.time() - req["issued_at"] > 30:
        _perm_grants[(req["plugin_id"], req["permission_id"])] = "denied"
        return make_envelope("permission.respond", data={"result": "timeout"})

    key = (req["plugin_id"], req["permission_id"])
    if granted:
        _perm_grants[key] = "granted"
        audit_log("grant", req["plugin_id"], req["permission_id"], None, "granted", "user")
        result = "granted"
    else:
        _perm_grants[key] = "denied"
        if dont_ask_again:
            _perm_dont_ask[key] = True
        audit_log("deny", req["plugin_id"], req["permission_id"], None, "denied", "user")
        result = "denied"

    return make_envelope("permission.respond", data={"result": result})


@app.post("/api/v1/permissions/grant")
async def perm_grant_owner(request: Request):
    """Owner 直接授予权限（Special 级）"""
    body = await request.json()
    plugin_id = body.get("plugin_id", "")
    permission_id = body.get("permission_id", "")

    if permission_id not in PERM_BY_ID:
        return make_envelope("permission.grant", error="unknown_permission")

    manifest = _perm_manifests.get(plugin_id)
    if not manifest or not any(e["permission_id"] == permission_id for e in manifest["entries"]):
        return make_envelope("permission.grant", data={"result": "not_declared"})

    key = (plugin_id, permission_id)
    if _perm_grants.get(key) == "granted":
        return make_envelope("permission.grant", data={"result": "already_granted"})

    _perm_grants[key] = "granted"
    audit_log("grant", plugin_id, permission_id, None, "granted", "owner")
    return make_envelope("permission.grant", data={"result": "granted"})


@app.delete("/api/v1/permissions/grant/{plugin_id}/{permission_id}")
async def perm_revoke(plugin_id: str, permission_id: str):
    """撤销权限"""
    key = (plugin_id, permission_id)
    if key not in _perm_grants:
        return make_envelope("permission.revoke", error="not_found")
    del _perm_grants[key]
    audit_log("revoke", plugin_id, permission_id, None, "revoked", "owner")
    return make_envelope("permission.revoke", data={"result": "revoked"})


@app.get("/api/v1/permissions/check/{plugin_id}/{permission_id}")
async def perm_check(plugin_id: str, permission_id: str):
    """检查权限状态"""
    key = (plugin_id, permission_id)
    state = _perm_grants.get(key, "not_declared")
    return make_envelope("permission.check", data={"state": state})


@app.get("/api/v1/permissions/list/{plugin_id}")
async def perm_list(plugin_id: str):
    """列出插件的所有权限状态"""
    manifest = _perm_manifests.get(plugin_id)
    if not manifest:
        return make_envelope("permission.list", error="not_found")

    permissions = []
    for entry in manifest["entries"]:
        pid = entry["permission_id"]
        state = _perm_grants.get((plugin_id, pid), "not_declared")
        defn = PERM_BY_ID.get(pid, {})
        permissions.append({
            "permission_id": pid,
            "name": defn.get("name", ""),
            "level": defn.get("level", ""),
            "group": defn.get("group", ""),
            "state": state,
            "optional": entry.get("optional", False),
        })
    return make_envelope("permission.list", data={"plugin_id": plugin_id, "permissions": permissions})


# ============================================================
# 权限审计 API
# ============================================================

@app.get("/api/v1/permissions/audit")
async def perm_audit():
    """获取权限审计日志"""
    return make_envelope("permission.audit", data={
        "entries": _perm_audit[-100:],  # 最近 100 条
        "total": len(_perm_audit),
    })


@app.get("/api/v1/permissions/audit/{plugin_id}")
async def perm_audit_plugin(plugin_id: str):
    """按插件过滤审计日志"""
    entries = [e for e in _perm_audit if e["plugin_id"] == plugin_id]
    return make_envelope("permission.audit", data={"plugin_id": plugin_id, "entries": entries[-50:], "total": len(entries)})


# ============================================================
# 边缘网关 API
# ============================================================

@app.get("/api/v1/edge/gateway/status")
async def edge_gateway_status():
    """网关状态"""
    return make_envelope("edge.gateway.status", data={
        **_edge_config,
        "paired_devices": len([d for d in _edge_devices.values() if d.get("status") == "paired"]),
        "blacklist_size": len(EDGE_BLACKLIST),
    })


@app.post("/api/v1/edge/gateway/proxy")
async def edge_gateway_proxy(request: Request):
    """边缘代理 — 判断是否允许设备调用 API"""
    body = await request.json()
    device_id = body.get("device_id", "")
    api_target = body.get("api_target", "")
    plugin_id = body.get("plugin_id", "")

    if not _edge_config["enabled"]:
        return make_envelope("edge.proxy", data={"decision": "gateway_disabled"})

    # 设备配对检查
    device = _edge_devices.get(device_id)
    if not device or device.get("status") != "paired":
        audit_log("blocked", plugin_id, "perm.lan.edge_proxy", api_target, "device_not_paired", device_id)
        return make_envelope("edge.proxy", data={"decision": "device_not_paired"})

    # 黑名单检查
    if api_target in EDGE_BLACKLIST:
        audit_log("blocked", plugin_id, "perm.lan.edge_proxy", api_target, "blacklisted", device_id)
        return make_envelope("edge.proxy", data={"decision": "blacklisted"})

    # 权限检查
    perm_state = _perm_grants.get((plugin_id, "perm.lan.edge_proxy"), "not_declared")
    if perm_state != "granted":
        # 检查是否有其他权限覆盖该 API
        perms = PERM_BY_API.get(api_target, [])
        has_perm = False
        for p in perms:
            if _perm_grants.get((plugin_id, p["id"])) == "granted":
                has_perm = True
                break
        if not has_perm and perms:
            audit_log("blocked", plugin_id, "perm.lan.edge_proxy", api_target, "permission_denied", device_id)
            return make_envelope("edge.proxy", data={"decision": "permission_denied"})

    # 速率限制
    now = time.time()
    window = _edge_rate[device_id]
    while window and window[0] < now - 60:
        window.popleft()
    if len(window) >= _edge_config["rate_limit"]:
        audit_log("blocked", plugin_id, "perm.lan.edge_proxy", api_target, "rate_limited", device_id)
        return make_envelope("edge.proxy", data={"decision": "rate_limited"})
    window.append(now)

    audit_log("check", plugin_id, "perm.lan.edge_proxy", api_target, "allowed", device_id)
    return make_envelope("edge.proxy", data={"decision": "allowed"})


@app.put("/api/v1/edge/gateway/config")
async def edge_gateway_config(request: Request):
    """更新网关配置"""
    body = await request.json()
    for key in ["enabled", "port", "rate_limit"]:
        if key in body:
            _edge_config[key] = body[key]
    return make_envelope("edge.gateway.config", data={"status": "updated", **_edge_config})


# ============================================================
# 设备发现 API
# ============================================================

@app.get("/api/v1/edge/devices")
async def edge_devices_list():
    """列出所有设备"""
    return make_envelope("edge.devices", data={
        "items": list(_edge_devices.values()),
        "count": len(_edge_devices),
    })


@app.post("/api/v1/edge/devices/discover")
async def edge_devices_discover(request: Request):
    """发现新设备"""
    body = await request.json()
    device_id = body.get("device_id", "")
    name = body.get("name", "")
    device_type = body.get("device_type", "other")
    ip = body.get("ip_address", "")

    if not device_id:
        return make_envelope("edge.devices.discover", error="bad_request")

    _edge_devices[device_id] = {
        "device_id": device_id,
        "name": name,
        "device_type": device_type,
        "status": "discovered",
        "ip_address": ip,
        "last_seen": int(time.time()),
        "paired_at": None,
    }
    return make_envelope("edge.devices.discover", data=_edge_devices[device_id])


@app.post("/api/v1/edge/devices/{device_id}/pair")
async def edge_devices_pair(device_id: str):
    """生成配对码"""
    device = _edge_devices.get(device_id)
    if not device:
        return make_envelope("edge.devices.pair", error="unknown_device")

    code = f"{abs(hash(device_id + str(time.time()))) % 1000000:06d}"
    _edge_pairing_codes[code] = {"device_id": device_id, "issued_at": time.time(), "ttl": 60}
    device["status"] = "pairing"
    return make_envelope("edge.devices.pair", data={"device_id": device_id, "pair_code": code, "ttl": 60})


@app.post("/api/v1/edge/devices/pair/confirm")
async def edge_devices_pair_confirm(request: Request):
    """确认配对"""
    body = await request.json()
    code = body.get("pair_code", "")

    pc = _edge_pairing_codes.pop(code, None)
    if not pc:
        return make_envelope("edge.devices.pair.confirm", error="invalid_code")

    if time.time() - pc["issued_at"] > pc["ttl"]:
        return make_envelope("edge.devices.pair.confirm", error="code_expired")

    device = _edge_devices.get(pc["device_id"])
    if not device:
        return make_envelope("edge.devices.pair.confirm", error="unknown_device")

    if device["status"] == "paired":
        return make_envelope("edge.devices.pair.confirm", error="already_paired")

    paired = sum(1 for d in _edge_devices.values() if d.get("status") == "paired")
    if paired >= 8:
        return make_envelope("edge.devices.pair.confirm", error="max_devices_reached")

    device["status"] = "paired"
    device["paired_at"] = int(time.time())
    return make_envelope("edge.devices.pair.confirm", data={"device_id": pc["device_id"], "status": "paired"})


@app.delete("/api/v1/edge/devices/{device_id}/unpair")
async def edge_devices_unpair(device_id: str):
    """解除配对"""
    device = _edge_devices.get(device_id)
    if not device:
        return make_envelope("edge.devices.unpair", error="not_found")
    device["status"] = "offline"
    device["paired_at"] = None
    return make_envelope("edge.devices.unpair", data={"device_id": device_id, "status": "offline"})


# ============================================================
# 跨设备同步 API
# ============================================================

@app.post("/api/v1/edge/sync/start")
async def edge_sync_start(request: Request):
    """发起同步"""
    body = await request.json()
    device_id = body.get("device_id", "")
    direction = body.get("direction", "push")
    domains = body.get("domains", ["instances"])

    session_id = derive_id(f"sync/{device_id}/{direction}/{time.time_ns()}")
    _sync_sessions[session_id] = {
        "session_id": session_id,
        "device_id": device_id,
        "direction": direction,
        "domains": domains,
        "state": "syncing",
        "started_at": int(time.time()),
        "completed_at": None,
        "conflicts": [],
        "synced_count": 0,
    }
    return make_envelope("edge.sync.start", data=_sync_sessions[session_id])


@app.post("/api/v1/edge/sync/{session_id}/complete")
async def edge_sync_complete(session_id: str, request: Request):
    """完成同步"""
    body = await request.json()
    session = _sync_sessions.get(session_id)
    if not session:
        return make_envelope("edge.sync.complete", error="not_found")
    session["state"] = "conflict" if session["conflicts"] else "completed"
    session["synced_count"] = body.get("synced_count", 0)
    session["completed_at"] = int(time.time())
    return make_envelope("edge.sync.complete", data=session)


@app.post("/api/v1/edge/sync/{session_id}/conflict")
async def edge_sync_conflict(session_id: str, request: Request):
    """添加同步冲突"""
    body = await request.json()
    session = _sync_sessions.get(session_id)
    if not session:
        return make_envelope("edge.sync.conflict", error="not_found")
    session["conflicts"].append({
        "domain": body.get("domain", ""),
        "resource_id": body.get("resource_id", ""),
        "local_timestamp": body.get("local_timestamp", 0),
        "remote_timestamp": body.get("remote_timestamp", 0),
    })
    session["state"] = "conflict"
    return make_envelope("edge.sync.conflict", data={"added": True, "conflicts": len(session["conflicts"])})


@app.get("/api/v1/edge/sync/sessions")
async def edge_sync_sessions():
    """列出同步会话"""
    return make_envelope("edge.sync.sessions", data={
        "items": list(_sync_sessions.values()),
        "count": len(_sync_sessions),
    })


# ============================================================
# 边缘缓存 API
# ============================================================

@app.get("/api/v1/edge/cache")
async def edge_cache_list():
    """缓存列表"""
    return make_envelope("edge.cache.list", data={
        "entries": [{"key": k, **{kk: vv for kk, vv in v.items() if kk != "value"}} for k, v in _edge_cache.items()],
        "count": len(_edge_cache),
        "total_size": sum(v.get("size", 0) for v in _edge_cache.values()),
    })


@app.put("/api/v1/edge/cache/{key}")
async def edge_cache_put(key: str, request: Request):
    """写入缓存"""
    body = await request.json()
    value = body.get("value")
    policy = body.get("policy", "medium")
    _edge_cache[key] = {
        "key": key,
        "value": value,
        "policy": policy,
        "created_at": int(time.time()),
        "hit_count": 0,
        "size": len(str(value)),
    }
    return make_envelope("edge.cache.put", data={"key": key, "stored": True})


@app.get("/api/v1/edge/cache/{key}")
async def edge_cache_get(key: str):
    """读取缓存"""
    entry = _edge_cache.get(key)
    if not entry:
        return make_envelope("edge.cache.get", error="not_found")
    entry["hit_count"] += 1
    return make_envelope("edge.cache.get", data={"key": key, "value": entry["value"], "hit_count": entry["hit_count"]})


@app.delete("/api/v1/edge/cache/{key}")
async def edge_cache_delete(key: str):
    """删除缓存"""
    if key not in _edge_cache:
        return make_envelope("edge.cache.delete", error="not_found")
    del _edge_cache[key]
    return make_envelope("edge.cache.delete", data={"key": key, "deleted": True})


# ============================================================
# 启动
# ============================================================

if __name__ == "__main__":
    import uvicorn
    print("=" * 60)
    print("KCU Launcher REST API — 边缘区与权限扩展")
    print("署名: GLM | 许可: GPL-3.0")
    print("=" * 60)
    print(f"权限目录: {len(PERMISSION_CATALOG)} 条权限, {len(PERMISSION_GROUPS)} 个组")
    print(f"边缘网关: 端口 {_edge_config['port']}, 黑名单 {len(EDGE_BLACKLIST)} 条")
    print(f"监听: http://127.0.0.1:9877")
    print(f"API 文档: http://127.0.0.1:9877/docs")
    print("=" * 60)
    uvicorn.run(app, host="127.0.0.1", port=9877, log_level="info")
