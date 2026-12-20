#!/usr/bin/env python3
"""
KCU Launcher REST API — 可运行演示服务
=======================================

基于 Rust 内核 API 设计的 Python FastAPI 参考实现。
完整复现设计文档中的所有 API 端点、信封格式、认证机制、确认机制和三层安全模型。

署名: GLM
许可: GPL-3.0
基础项目: https://github.com/kongbai9288/KCU-launcher-for-pc

运行方式:
    pip3 install fastapi uvicorn
    python3 server.py
    # 默认监听 http://127.0.0.1:9876

测试:
    curl http://127.0.0.1:9876/api/v1/system/info
    curl http://127.0.0.1:9876/api/v1/system/health
    curl -X POST http://127.0.0.1:9876/api/v1/instances -H "Content-Type: application/json" -d '{"name":"test","version":"1.0"}'
"""

import hashlib
import time
import uuid
from collections import defaultdict, deque
from typing import Any, Optional

from fastapi import FastAPI, Request, HTTPException, Depends
from fastapi.responses import JSONResponse
from pydantic import BaseModel

# ============================================================
# 信封系统 — 对齐 core::envelope::Envelope
# ============================================================

NAMESPACE_OID = uuid.UUID("6ba7b812-9dad-11d1-80b4-00c04fd430c8")

_seq_counter = 0

def derive_id(name: str) -> str:
    """RFC 9562 v5 UUID — 对齐 core::envelope::derive_id"""
    return str(uuid.uuid5(NAMESPACE_OID, name))

def make_envelope(target: str, data: Any = None, error: Optional[str] = None) -> dict:
    """构造信封响应 — 对齐 core::envelope::Envelope::to_json_string"""
    global _seq_counter
    _seq_counter += 1
    name = f"kcu/{time.time_ns()}/{_seq_counter}/{target}"
    return {
        "request_id": derive_id(name),
        "kind": "Response",
        "target": target,
        "data": data,
        "error": error,
    }


# ============================================================
# 认证系统 — 对齐 core::consent + plugins::api_catalog::ActorTier
# ============================================================

class ActorTier:
    OUTER_PLUGIN = "outer_plugin"
    CERTIFIED_INNER = "certified_inner"
    OWNER = "owner"

class AuthContext:
    def __init__(self, actor_id: str, tier: str):
        self.actor_id = actor_id
        self.tier = tier

    @property
    def is_owner(self) -> bool:
        return self.tier == ActorTier.OWNER

    @property
    def is_certified(self) -> bool:
        return self.tier in (ActorTier.CERTIFIED_INNER, ActorTier.OWNER)


# Token 存储
_owner_token: Optional[str] = None
_plugin_tokens: dict[str, dict] = {}  # token -> {actor_id, tier, expires_at}

# 模拟数据存储
_instances: dict[str, dict] = {}
_plugins: dict[str, dict] = {}
_downloads: dict[str, dict] = {}
_download_sources: list[dict] = []
_ai_sessions: dict[str, dict] = {}
_notices: list[dict] = []
_world_projects: dict[str, dict] = {}
_config: dict[str, Any] = {
    "language": "zh-CN",
    "theme": "auto",
    "max_concurrent_downloads": 3,
    "api_port": 9876,
}
_appearance: dict[str, Any] = {
    "theme": "auto",
    "accent_color": "#0066CC",
    "font_size": 14,
    "banner_design": "default",
    "widget_layout": "standard",
}
_update_policy: dict[str, Any] = {
    "auto_check": True,
    "auto_download": False,
    "auto_install": False,
    "channel": "stable",
    "require_signature": True,
}
_confirmations: dict[str, dict] = {}  # token -> {target, actor_id, expires_at}
_rate_windows: dict[str, deque] = defaultdict(lambda: deque(maxlen=300))
_RATE_LIMIT = 300  # owner rate limit


# ============================================================
# 认证依赖
# ============================================================

def authenticate(request: Request) -> AuthContext:
    auth_header = request.headers.get("Authorization", "")

    if _owner_token is None:
        return AuthContext("owner", ActorTier.OWNER)

    if not auth_header.startswith("Bearer "):
        raise HTTPException(status_code=401, detail=make_envelope("auth", error="missing_token"))

    token = auth_header[7:]

    if token == _owner_token:
        return AuthContext("owner", ActorTier.OWNER)

    entry = _plugin_tokens.get(token)
    if entry:
        if entry.get("expires_at") and time.time() > entry["expires_at"]:
            raise HTTPException(status_code=401, detail=make_envelope("auth", error="token_expired"))
        return AuthContext(entry["actor_id"], entry["tier"])

    raise HTTPException(status_code=401, detail=make_envelope("auth", error="invalid_token"))


def check_tier(auth: AuthContext, required: str):
    """权限检查 — 对齐 api_catalog 三层安全模型"""
    tier_order = {ActorTier.OUTER_PLUGIN: 0, ActorTier.CERTIFIED_INNER: 1, ActorTier.OWNER: 2}
    required_order = tier_order.get(required, 0)
    auth_order = tier_order.get(auth.tier, 0)
    if auth_order < required_order:
        raise HTTPException(status_code=403, detail=make_envelope("route", error="forbidden"))


def check_rate_limit(auth: AuthContext):
    now = time.time()
    window = _rate_windows[auth.actor_id]
    while window and window[0] < now - 60:
        window.popleft()
    if len(window) >= _RATE_LIMIT:
        raise HTTPException(status_code=429, detail=make_envelope("rate_limit", error="rate_limited"))
    window.append(now)


def check_confirmation(request: Request, target: str, auth: AuthContext, needs_confirm: bool):
    """确认机制 — 对齐设计文档中的破坏性操作确认流程"""
    if not needs_confirm:
        return True

    body = getattr(request.state, "json_body", {})
    confirm_token = body.get("confirm_token")

    if not confirm_token:
        token = derive_id(f"confirm/{target}/{auth.actor_id}/{time.time_ns()}")
        _confirmations[token] = {
            "target": target,
            "actor_id": auth.actor_id,
            "expires_at": time.time() + 30,
        }
        env = make_envelope(target, error="needs_confirmation")
        env["confirm_token"] = token
        env["confirm_expires_in"] = 30
        raise HTTPException(status_code=409, detail=env)

    entry = _confirmations.pop(confirm_token, None)
    if not entry or time.time() > entry["expires_at"]:
        env = make_envelope(target, error="confirm_token_invalid_or_expired")
        raise HTTPException(status_code=409, detail=env)

    if entry["target"] != target or entry["actor_id"] != auth.actor_id:
        env = make_envelope(target, error="confirm_token_mismatch")
        raise HTTPException(status_code=409, detail=env)

    return True


# ============================================================
# FastAPI 应用
# ============================================================

app = FastAPI(
    title="KCU Launcher REST API",
    version="0.0.0",
    description="KCU Launcher for PC — REST API Server\n\n署名: GLM\n许可: GPL-3.0\n基础项目: https://github.com/kongbai9288/KCU-launcher-for-pc",
)

@app.middleware("http")
async def json_body_middleware(request: Request, call_next):
    """解析 JSON body 到 request.state 供确认机制使用"""
    import json as _json
    body_bytes = await request.body()
    try:
        request.state.json_body = _json.loads(body_bytes) if body_bytes else {}
    except Exception:
        request.state.json_body = {}
    response = await call_next(request)
    return response


# ============================================================
# 异常处理器 — 统一信封格式输出
# ============================================================

@app.exception_handler(HTTPException)
async def http_exception_handler(request: Request, exc: HTTPException):
    if isinstance(exc.detail, dict):
        return JSONResponse(status_code=exc.status_code, content=exc.detail)
    return JSONResponse(
        status_code=exc.status_code,
        content=make_envelope("error", error=str(exc.detail)),
    )


# ============================================================
# 系统 API
# ============================================================

@app.get("/api/v1/system/info")
async def system_info(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("system.info", data={
        "name": "KCU Launcher",
        "version": "0.0.0",
        "edition": "2021",
        "api_version": "v1",
        "api_schema": 1,
        "license": "GPL-3.0",
        "author": "GLM",
    })


@app.get("/api/v1/system/health")
async def system_health(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("system.health", data={
        "status": "healthy",
        "api_count": len(_plugins),
        "uptime": int(time.time()),
        "timestamp": int(time.time()),
    })


@app.get("/api/v1/system/stats")
async def system_stats(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("system.stats", data={
        "registered_apis": sum(len(p.get("apis", [])) for p in _plugins.values()),
        "active_providers": len(_plugins),
        "instances": len(_instances),
        "downloads": len(_downloads),
        "notices_unread": sum(1 for n in _notices if not n["read"]),
    })


@app.get("/api/v1/system/diagnostics")
async def system_diagnostics(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.CERTIFIED_INNER)
    return make_envelope("system.diagnostics", data={
        "instances": len(_instances),
        "plugins": len(_plugins),
        "downloads": len(_downloads),
        "ai_sessions": len(_ai_sessions),
        "world_projects": len(_world_projects),
        "notices": len(_notices),
        "config": _config,
        "memory": "ok",
    })


@app.post("/api/v1/system/shutdown")
async def system_shutdown(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.OWNER)
    check_confirmation(request, "system.shutdown", auth, needs_confirm=True)
    return make_envelope("system.shutdown", data={
        "status": "shutting_down",
        "initiated_by": auth.actor_id,
    })


# ============================================================
# 实例管理 API
# ============================================================

@app.get("/api/v1/instances")
async def instance_list(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("instance.list", data={
        "items": list(_instances.values()),
        "count": len(_instances),
    })


@app.post("/api/v1/instances")
async def instance_create(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    body = request.state.json_body
    name = body.get("name", "unnamed")
    version = body.get("version", "latest")
    instance_id = derive_id(f"instance/{name}/{time.time_ns()}")
    instance = {
        "id": instance_id,
        "name": name,
        "version": version,
        "status": "idle",
        "created_at": int(time.time()),
        "updated_at": int(time.time()),
    }
    _instances[instance_id] = instance
    return make_envelope("instance.create", data=instance)


@app.get("/api/v1/instances/{instance_id}")
async def instance_read(instance_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    inst = _instances.get(instance_id)
    if not inst:
        return make_envelope("instance.read", error="not_found")
    return make_envelope("instance.read", data=inst)


@app.put("/api/v1/instances/{instance_id}")
async def instance_update(instance_id: str, request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    inst = _instances.get(instance_id)
    if not inst:
        return make_envelope("instance.update", error="not_found")
    body = request.state.json_body
    for key in ["name", "version"]:
        if key in body:
            inst[key] = body[key]
    inst["updated_at"] = int(time.time())
    return make_envelope("instance.update", data=inst)


@app.delete("/api/v1/instances/{instance_id}")
async def instance_delete(instance_id: str, request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_confirmation(request, "instance.delete", auth, needs_confirm=True)
    if instance_id not in _instances:
        return make_envelope("instance.delete", error="not_found")
    del _instances[instance_id]
    return make_envelope("instance.delete", data={"id": instance_id, "deleted": True})


@app.post("/api/v1/instances/{instance_id}/launch")
async def instance_launch(instance_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    inst = _instances.get(instance_id)
    if not inst:
        return make_envelope("instance.launch", error="not_found")
    inst["status"] = "launching"
    inst["updated_at"] = int(time.time())
    return make_envelope("instance.launch", data={"id": instance_id, "status": "launching"})


@app.post("/api/v1/instances/{instance_id}/stop")
async def instance_stop(instance_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    inst = _instances.get(instance_id)
    if not inst:
        return make_envelope("instance.stop", error="not_found")
    inst["status"] = "stopped"
    inst["updated_at"] = int(time.time())
    return make_envelope("instance.stop", data={"id": instance_id, "status": "stopped"})


@app.get("/api/v1/instances/{instance_id}/progress")
async def instance_progress(instance_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("instance.launch_progress", data={
        "id": instance_id,
        "percent": 0,
        "stage": "initializing",
    })


@app.post("/api/v1/instances/{instance_id}/import")
async def instance_import(instance_id: str, request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.CERTIFIED_INNER)
    body = request.state.json_body
    source = body.get("source", "")
    return make_envelope("instance.import", data={
        "id": instance_id,
        "source": source,
        "status": "imported",
    })


@app.post("/api/v1/instances/{instance_id}/rollback")
async def instance_rollback(instance_id: str, request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.CERTIFIED_INNER)
    check_confirmation(request, "instance.rollback", auth, needs_confirm=True)
    body = request.state.json_body
    target_version = body.get("target_version", "")
    return make_envelope("instance.rollback", data={
        "id": instance_id,
        "target_version": target_version,
        "status": "rolled_back",
    })


# ============================================================
# 插件管理 API
# ============================================================

@app.get("/api/v1/plugins")
async def plugin_list(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("plugin.list", data={
        "items": list(_plugins.values()),
        "count": len(_plugins),
    })


@app.get("/api/v1/plugins/catalog")
async def plugin_catalog(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    # 模拟 api_catalog summary
    return make_envelope("plugin.catalog", data={
        "total_apis": 200,
        "domain_count": 28,
        "tier": {"outer": 120, "inner": 55, "core": 25},
        "needs_confirmation": 35,
        "self_deny": 8,
        "direct_read_denied": 3,
        "certified_only": 15,
        "owner_only": 5,
    })


@app.post("/api/v1/plugins/load")
async def plugin_load(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.CERTIFIED_INNER)
    body = request.state.json_body
    plugin_id = body.get("plugin_id", "")
    version = body.get("version", "0.0.0")
    if not plugin_id:
        return make_envelope("plugin.load", error="bad_request")
    plugin = {
        "id": plugin_id,
        "name": body.get("name", plugin_id),
        "version": version,
        "provider": auth.actor_id,
        "certified": False,
        "loaded": True,
        "capabilities": body.get("capabilities", []),
        "apis": [],
    }
    _plugins[plugin_id] = plugin
    return make_envelope("plugin.load", data=plugin)


@app.post("/api/v1/plugins/{plugin_id}/unload")
async def plugin_unload(plugin_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.CERTIFIED_INNER)
    # selfdeny: 插件不能卸载自己（除非 Owner）
    if plugin_id == auth.actor_id and not auth.is_owner:
        return make_envelope("plugin.unload", error="self_management_denied")
    if plugin_id not in _plugins:
        return make_envelope("plugin.unload", error="not_found")
    plugin = _plugins.pop(plugin_id)
    return make_envelope("plugin.unload", data={
        "plugin_id": plugin_id,
        "unregistered_apis": len(plugin.get("apis", [])),
        "status": "unloaded",
    })


@app.get("/api/v1/plugins/{plugin_id}")
async def plugin_read(plugin_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    plugin = _plugins.get(plugin_id)
    if not plugin:
        return make_envelope("plugin.read", error="not_found")
    return make_envelope("plugin.read", data=plugin)


@app.get("/api/v1/plugins/{plugin_id}/apis")
async def plugin_apis(plugin_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    plugin = _plugins.get(plugin_id)
    if not plugin:
        return make_envelope("plugin.apis", error="not_found")
    apis = plugin.get("apis", [])
    return make_envelope("plugin.apis", data={
        "plugin_id": plugin_id,
        "count": len(apis),
        "apis": apis,
    })


@app.post("/api/v1/plugins/{plugin_id}/invoke")
async def plugin_invoke(plugin_id: str, request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    body = request.state.json_body
    api_id = body.get("api", "")
    payload = body.get("payload", {})
    if not api_id:
        return make_envelope("plugin.invoke", error="bad_request")
    plugin = _plugins.get(plugin_id)
    if not plugin:
        return make_envelope("plugin.invoke", error="not_found")
    # 模拟 API 调用
    apis = {a["id"]: a for a in plugin.get("apis", [])}
    if api_id not in apis:
        return make_envelope("plugin.invoke", data={"outcome": "absent", "api": api_id})
    # 模拟执行
    return make_envelope("plugin.invoke", data={
        "outcome": "ok",
        "api": api_id,
        "result": payload,  # echo
    })


@app.post("/api/v1/plugins/{plugin_id}/certify")
async def plugin_certify(plugin_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.OWNER)
    plugin = _plugins.get(plugin_id)
    if not plugin:
        return make_envelope("plugin.certify", error="not_found")
    plugin["certified"] = True
    return make_envelope("plugin.certify", data={
        "plugin_id": plugin_id,
        "certified": True,
        "certified_by": auth.actor_id,
    })


# ============================================================
# 下载管理 API
# ============================================================

@app.get("/api/v1/downloads")
async def download_history(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("download.history", data={
        "items": list(_downloads.values()),
        "count": len(_downloads),
    })


@app.post("/api/v1/downloads")
async def download_create(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    body = request.state.json_body
    url = body.get("url", "")
    filename = body.get("filename", "")
    if not url:
        return make_envelope("download.create", error="bad_request")
    task_id = derive_id(f"download/{url}/{time.time_ns()}")
    task = {
        "id": task_id,
        "url": url,
        "filename": filename,
        "status": "pending",
        "progress": 0.0,
        "size": 0,
        "downloaded": 0,
        "created_at": int(time.time()),
    }
    _downloads[task_id] = task
    return make_envelope("download.create", data=task)


@app.get("/api/v1/downloads/{task_id}")
async def download_read(task_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    task = _downloads.get(task_id)
    if not task:
        return make_envelope("download.read", error="not_found")
    return make_envelope("download.read", data=task)


@app.delete("/api/v1/downloads/{task_id}")
async def download_cancel(task_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    if task_id not in _downloads:
        return make_envelope("download.cancel", error="not_found")
    _downloads[task_id]["status"] = "cancelled"
    return make_envelope("download.cancel", data={"id": task_id, "status": "cancelled"})


@app.get("/api/v1/downloads/sources")
async def download_sources(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("download.sources", data={
        "items": _download_sources,
        "count": len(_download_sources),
    })


@app.post("/api/v1/downloads/sources")
async def download_add_source(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.CERTIFIED_INNER)
    body = request.state.json_body
    url = body.get("url", "")
    name = body.get("name", "")
    if not url:
        return make_envelope("download.sources.add", error="bad_request")
    source = {"name": name, "url": url, "status": "active"}
    _download_sources.append(source)
    return make_envelope("download.sources.add", data=source)


# ============================================================
# 更新管理 API
# ============================================================

@app.get("/api/v1/updates/check")
async def update_check(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("update.check", data={
        "current_version": "0.0.0",
        "latest_version": "0.0.0",
        "has_update": False,
        "release_notes": "",
        "verified": True,
    })


@app.post("/api/v1/updates/apply")
async def update_apply(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.OWNER)
    check_confirmation(request, "update.apply", auth, needs_confirm=True)
    body = request.state.json_body
    version = body.get("version", "latest")
    return make_envelope("update.apply", data={
        "target_version": version,
        "status": "applying",
        "initiated_by": auth.actor_id,
    })


@app.get("/api/v1/updates/policy")
async def update_policy(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.CERTIFIED_INNER)
    return make_envelope("update.policy", data=_update_policy)


@app.put("/api/v1/updates/policy")
async def update_set_policy(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.OWNER)
    body = request.state.json_body
    for key in ["auto_check", "auto_download", "auto_install", "channel", "require_signature"]:
        if key in body:
            _update_policy[key] = body[key]
    return make_envelope("update.policy.set", data={"status": "updated", **_update_policy})


# ============================================================
# 配置管理 API
# ============================================================

@app.get("/api/v1/config")
async def config_read(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("config.read", data=_config)


@app.put("/api/v1/config")
async def config_write(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.OWNER)
    body = request.state.json_body
    for key in ["language", "theme", "max_concurrent_downloads", "api_port"]:
        if key in body:
            _config[key] = body[key]
    return make_envelope("config.write", data={"status": "saved", **_config})


@app.get("/api/v1/config/appearance")
async def config_appearance(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("config.appearance", data=_appearance)


@app.put("/api/v1/config/appearance")
async def config_set_appearance(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.OWNER)
    body = request.state.json_body
    for key in ["theme", "accent_color", "font_size", "banner_design", "widget_layout"]:
        if key in body:
            _appearance[key] = body[key]
    return make_envelope("config.appearance.set", data={"status": "saved", **_appearance})


@app.get("/api/v1/config/region")
async def config_region(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("config.region", data={
        "region": "cn",
        "download_mirror": "default",
        "timezone": "Asia/Shanghai",
    })


# ============================================================
# AI 网关 API
# ============================================================

@app.post("/api/v1/ai/chat")
async def ai_chat(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    body = request.state.json_body
    message = body.get("message", "")
    session_id = body.get("session_id", "")
    if not message:
        return make_envelope("ai.chat", error="bad_request")
    response_id = derive_id(f"ai/chat/{message}/{time.time_ns()}")
    return make_envelope("ai.chat", data={
        "response_id": response_id,
        "session_id": session_id,
        "reply": f"[AI] Received: {message}",
        "status": "completed",
    })


@app.get("/api/v1/ai/sessions")
async def ai_sessions(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("ai.sessions", data={
        "items": list(_ai_sessions.values()),
        "count": len(_ai_sessions),
    })


@app.post("/api/v1/ai/sessions")
async def ai_create_session(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    body = request.state.json_body
    title = body.get("title", "New Session")
    model = body.get("model", "default")
    session_id = derive_id(f"ai/session/{title}/{time.time_ns()}")
    session = {
        "session_id": session_id,
        "title": title,
        "model": model,
        "status": "created",
        "created_at": int(time.time()),
    }
    _ai_sessions[session_id] = session
    return make_envelope("ai.session.create", data=session)


@app.delete("/api/v1/ai/sessions/{session_id}")
async def ai_delete_session(session_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    if session_id not in _ai_sessions:
        return make_envelope("ai.session.delete", error="not_found")
    del _ai_sessions[session_id]
    return make_envelope("ai.session.delete", data={"session_id": session_id, "status": "deleted"})


# ============================================================
# 搜索 API
# ============================================================

@app.get("/api/v1/search")
async def search_query(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    q = request.query_params.get("q", "")
    results = []
    # 搜索实例
    for inst in _instances.values():
        if q.lower() in inst.get("name", "").lower():
            results.append({"type": "instance", "id": inst["id"], "name": inst["name"]})
    # 搜索插件
    for plugin in _plugins.values():
        if q.lower() in plugin.get("name", "").lower():
            results.append({"type": "plugin", "id": plugin["id"], "name": plugin["name"]})
    return make_envelope("search.query", data={
        "query": q,
        "items": results,
        "count": len(results),
    })


@app.get("/api/v1/search/filters")
async def search_filters(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("search.filters", data={
        "categories": ["instance", "plugin", "download", "mod", "world"],
        "sort_options": ["relevance", "name", "date", "size"],
    })


# ============================================================
# 通知 API
# ============================================================

@app.get("/api/v1/notices")
async def notice_list(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("notice.list", data={
        "items": _notices,
        "count": len(_notices),
        "unread": sum(1 for n in _notices if not n["read"]),
    })


@app.post("/api/v1/notices/{notice_id}/read")
async def notice_read(notice_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    for n in _notices:
        if n["id"] == notice_id:
            n["read"] = True
            return make_envelope("notice.read", data={"notice_id": notice_id, "status": "read"})
    return make_envelope("notice.read", error="not_found")


# ============================================================
# 世界编辑器 API
# ============================================================

@app.get("/api/v1/world/projects")
async def world_list(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("world.list", data={
        "items": list(_world_projects.values()),
        "count": len(_world_projects),
    })


@app.post("/api/v1/world/projects")
async def world_create(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    body = request.state.json_body
    name = body.get("name", "unnamed")
    project_id = derive_id(f"world/{name}/{time.time_ns()}")
    project = {
        "id": project_id,
        "name": name,
        "status": "created",
        "created_at": int(time.time()),
        "data": body.get("data", {}),
    }
    _world_projects[project_id] = project
    return make_envelope("world.create", data=project)


@app.get("/api/v1/world/projects/{project_id}")
async def world_read(project_id: str, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    project = _world_projects.get(project_id)
    if not project:
        return make_envelope("world.read", error="not_found")
    return make_envelope("world.read", data=project)


@app.put("/api/v1/world/projects/{project_id}")
async def world_update(project_id: str, request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    project = _world_projects.get(project_id)
    if not project:
        return make_envelope("world.update", error="not_found")
    body = request.state.json_body
    for key in ["name", "data"]:
        if key in body:
            project[key] = body[key]
    return make_envelope("world.update", data={"id": project_id, "status": "updated", **project})


@app.delete("/api/v1/world/projects/{project_id}")
async def world_delete(project_id: str, request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_confirmation(request, "world.delete", auth, needs_confirm=True)
    if project_id not in _world_projects:
        return make_envelope("world.delete", error="not_found")
    del _world_projects[project_id]
    return make_envelope("world.delete", data={"id": project_id, "status": "deleted"})


# ============================================================
# 凭证管理 API
# ============================================================

@app.post("/api/v1/auth/use-credential")
async def auth_use_credential(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    body = request.state.json_body
    scope = body.get("scope", "")
    return make_envelope("auth.use_credential", data={
        "scope": scope,
        "transport": "in_process",
        "audited": True,
        "status": "used",
    })


@app.get("/api/v1/auth/status")
async def auth_status(auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    return make_envelope("auth.status", data={
        "actor_id": auth.actor_id,
        "tier": auth.tier,
        "authenticated": True,
    })


@app.post("/api/v1/auth/consent")
async def auth_consent(request: Request, auth: AuthContext = Depends(authenticate)):
    check_rate_limit(auth)
    check_tier(auth, ActorTier.OWNER)
    body = request.state.json_body
    actor_id = body.get("actor_id", "")
    tier = body.get("tier", ActorTier.OUTER_PLUGIN)
    ttl = body.get("ttl_secs")
    if not actor_id:
        return make_envelope("auth.consent", error="bad_request")
    token = derive_id(f"token/{actor_id}/{tier}/{time.time_ns()}")
    _plugin_tokens[token] = {
        "actor_id": actor_id,
        "tier": tier,
        "expires_at": time.time() + ttl if ttl else None,
    }
    return make_envelope("auth.consent", data={
        "token": token,
        "actor_id": actor_id,
        "tier": tier,
        "ttl_secs": ttl,
    })


# ============================================================
# 启动入口
# ============================================================

if __name__ == "__main__":
    import uvicorn
    print("=" * 60)
    print("KCU Launcher REST API Server")
    print("署名: GLM")
    print("许可: GPL-3.0")
    print("基础项目: https://github.com/kongbai9288/KCU-launcher-for-pc")
    print("=" * 60)
    print(f"监听: http://127.0.0.1:9876")
    print(f"API 文档: http://127.0.0.1:9876/docs")
    print(f"认证: 已关闭（开发模式，所有请求视为 Owner）")
    print("=" * 60)
    uvicorn.run(app, host="127.0.0.1", port=9876, log_level="info")
