#!/usr/bin/env python3
"""
KCU Launcher REST API — 自检层（Diagnostics Layer）
====================================================

提供启动器运行时自我诊断能力：
1. 检查定义 — 40+ 条自检规则，覆盖 6 个域
2. 执行引擎 — 串行执行，依赖排序，结构化报告
3. 报告系统 — pass/warn/fail 分类，历史回溯
4. 校验规则 — 12 条架构不变式

署名: GLM
许可: GPL-3.0
"""

import time
import uuid
import os
import sys
from collections import defaultdict, deque
from typing import Any, Optional

from fastapi import FastAPI, Request, HTTPException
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
# 检查域定义
# ============================================================

DOMAINS = ["core", "api_server", "permissions", "edge", "security", "runtime"]

# ============================================================
# 检查定义注册表（40 条）
# ============================================================

CHECKS = [
    # --- Core 域 ---
    {"id": "diag.core.envelope_format", "domain": "core", "name": "信封格式完整性", "desc": "Envelope 五字段完整", "severity": "fatal", "depends_on": [], "enabled": True, "remediation": "检查 Envelope::new 实现"},
    {"id": "diag.core.request_id_uniqueness", "domain": "core", "name": "request_id 唯一性", "desc": "近期窗口无重复 ID", "severity": "fail", "depends_on": ["diag.core.envelope_format"], "enabled": True, "remediation": "检查 derive_id 命名空间"},
    {"id": "diag.core.transport_constraint", "domain": "core", "name": "传输层约束", "desc": "凭证操作标记 local_only", "severity": "fatal", "depends_on": [], "enabled": True, "remediation": "检查 api_catalog Transport 设置"},
    {"id": "diag.core.kind_validity", "domain": "core", "name": "Kind 枚举有效性", "desc": "Kind 仅 Request/Response/Notification", "severity": "fail", "depends_on": ["diag.core.envelope_format"], "enabled": True, "remediation": "检查 Kind 参数合法性"},
    {"id": "diag.core.lan_channel_state", "domain": "core", "name": "LAN 通道状态机", "desc": "状态转换遵循 discover→pair→transfer→close", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "检查 ChannelState 转换逻辑"},
    {"id": "diag.core.envelope_serialization", "domain": "core", "name": "信封序列化正确性", "desc": "JSON 序列化字段顺序类型正确", "severity": "fail", "depends_on": ["diag.core.envelope_format"], "enabled": True, "remediation": "检查 to_json 方法"},
    {"id": "diag.core.error_propagation", "domain": "core", "name": "错误传播链", "desc": "内核错误通过 error 字段传播", "severity": "warn", "depends_on": ["diag.core.envelope_format"], "enabled": True, "remediation": "检查错误路径设置 error 字段"},

    # --- API Server 域 ---
    {"id": "diag.api.route_completeness", "domain": "api_server", "name": "路由完整性", "desc": "无悬空路由", "severity": "fail", "depends_on": [], "enabled": True, "remediation": "对比路由表与 handlers"},
    {"id": "diag.api.envelope_response", "domain": "api_server", "name": "API 响应信封格式", "desc": "处理器返回 Envelope", "severity": "fatal", "depends_on": ["diag.core.envelope_format"], "enabled": True, "remediation": "检查返回类型"},
    {"id": "diag.api.confirm_mechanism", "domain": "api_server", "name": "确认机制覆盖", "desc": "破坏性操作有 confirm_token", "severity": "fail", "depends_on": ["diag.api.route_completeness"], "enabled": True, "remediation": "添加确认流程"},
    {"id": "diag.api.auth_enforcement", "domain": "api_server", "name": "认证层级强制", "desc": "Inner/Core 强制 ActorTier", "severity": "fatal", "depends_on": ["diag.api.route_completeness"], "enabled": True, "remediation": "检查 auth.rs 校验"},
    {"id": "diag.api.selfdeny_rule", "domain": "api_server", "name": "selfdeny 规则", "desc": "插件不能卸载自身", "severity": "fail", "depends_on": ["diag.api.route_completeness"], "enabled": True, "remediation": "校验 plugin_id != actor_id"},
    {"id": "diag.api.pagination_consistency", "domain": "api_server", "name": "分页一致性", "desc": "page/page_size 格式统一", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "统一 PageQuery::from_query"},
    {"id": "diag.api.error_codes", "domain": "api_server", "name": "错误码规范", "desc": "标准化错误码", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "定义错误码枚举"},
    {"id": "diag.api.openapi_schema", "domain": "api_server", "name": "OpenAPI Schema", "desc": "端点有文档描述", "severity": "info", "depends_on": [], "enabled": False, "remediation": "添加 summary/description"},

    # --- Permissions 域 ---
    {"id": "diag.perm.catalog_integrity", "domain": "permissions", "name": "权限目录完整性", "desc": "无重复 ID, 前缀正确, >=30", "severity": "fail", "depends_on": [], "enabled": True, "remediation": "运行 catalog::validate()"},
    {"id": "diag.perm.api_coverage", "domain": "permissions", "name": "API 权限覆盖率", "desc": "每个 API 有权限覆盖", "severity": "warn", "depends_on": ["diag.perm.catalog_integrity"], "enabled": True, "remediation": "补充权限定义"},
    {"id": "diag.perm.level_distribution", "domain": "permissions", "name": "权限级别分布", "desc": "四级都有覆盖", "severity": "warn", "depends_on": ["diag.perm.catalog_integrity"], "enabled": True, "remediation": "确保四级非空"},
    {"id": "diag.perm.group_completeness", "domain": "permissions", "name": "权限组完整性", "desc": "10 组都有权限", "severity": "warn", "depends_on": ["diag.perm.catalog_integrity"], "enabled": True, "remediation": "检查 PermissionGroup::all"},
    {"id": "diag.perm.manifest_consistency", "domain": "permissions", "name": "Manifest 一致性", "desc": "Manifest 中权限 ID 存在于目录", "severity": "fail", "depends_on": ["diag.perm.catalog_integrity"], "enabled": True, "remediation": "检查权限 ID 拼写"},
    {"id": "diag.perm.orphan_grants", "domain": "permissions", "name": "孤儿授权检测", "desc": "授权记录的权限 ID 存在", "severity": "warn", "depends_on": ["diag.perm.catalog_integrity"], "enabled": True, "remediation": "清理孤儿授权"},
    {"id": "diag.perm.pending_timeout", "domain": "permissions", "name": "待处理请求超时", "desc": "无超时 pending 请求", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "清理超时 pending"},
    {"id": "diag.perm.dont_ask_orphans", "domain": "permissions", "name": "不再询问孤儿记录", "desc": "dont_ask 记录的权限存在", "severity": "info", "depends_on": ["diag.perm.catalog_integrity"], "enabled": True, "remediation": "清理失效记录"},
    {"id": "diag.perm.signature_only_enforcement", "domain": "permissions", "name": "签名权限强制", "desc": "Signature 仅签名匹配", "severity": "fatal", "depends_on": ["diag.perm.catalog_integrity"], "enabled": True, "remediation": "检查签名校验逻辑"},
    {"id": "diag.perm.special_owner_only", "domain": "permissions", "name": "Special Owner 限制", "desc": "Special 仅 Owner 授予", "severity": "fatal", "depends_on": ["diag.perm.catalog_integrity"], "enabled": True, "remediation": "检查 grant 接口 ActorTier"},

    # --- Edge 域 ---
    {"id": "diag.edge.gateway_status", "domain": "edge", "name": "网关启用状态", "desc": "网关正常启用端口可达", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "检查 GatewayConfig"},
    {"id": "diag.edge.blacklist_integrity", "domain": "edge", "name": "黑名单完整性", "desc": "包含所有凭证/Core API", "severity": "fatal", "depends_on": [], "enabled": True, "remediation": "补充黑名单条目"},
    {"id": "diag.edge.device_pair_state", "domain": "edge", "name": "设备配对状态", "desc": "配对数 <= 8, 无非法状态", "severity": "warn", "depends_on": ["diag.edge.gateway_status"], "enabled": True, "remediation": "清理无效设备"},
    {"id": "diag.edge.pairing_code_expiry", "domain": "edge", "name": "配对码过期", "desc": "无过期配对码残留", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "清理过期 pairing codes"},
    {"id": "diag.edge.cache_size", "domain": "edge", "name": "缓存大小健康", "desc": "条目 <= 512, 大小合规", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "触发 LRU 淘汰"},
    {"id": "diag.edge.cache_no_credentials", "domain": "edge", "name": "缓存不含凭证", "desc": "不存储凭证/Token", "severity": "fatal", "depends_on": ["diag.edge.cache_size"], "enabled": True, "remediation": "拦截 credential key"},
    {"id": "diag.edge.rate_limit_effective", "domain": "edge", "name": "速率限制有效", "desc": "limit > 0, 窗口清理正常", "severity": "warn", "depends_on": ["diag.edge.gateway_status"], "enabled": True, "remediation": "检查窗口清理逻辑"},
    {"id": "diag.edge.sync_session_health", "domain": "edge", "name": "同步会话健康", "desc": "无卡在 syncing 的会话", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "清理卡住的 sync 会话"},

    # --- Security 域 ---
    {"id": "diag.sec.credential_not_exposed", "domain": "security", "name": "凭证不出域", "desc": "auth.* 不经边缘代理", "severity": "fatal", "depends_on": ["diag.edge.blacklist_integrity"], "enabled": True, "remediation": "确保 auth.* 在黑名单"},
    {"id": "diag.sec.core_api_not_remote", "domain": "security", "name": "Core API 不可远程", "desc": "system.shutdown 等不可远程", "severity": "fatal", "depends_on": ["diag.edge.blacklist_integrity"], "enabled": True, "remediation": "确保在黑名单"},
    {"id": "diag.sec.token_transport", "domain": "security", "name": "Token 传输约束", "desc": "Token 用 in_process 传输", "severity": "fatal", "depends_on": ["diag.core.transport_constraint"], "enabled": True, "remediation": "检查 Transport::local_only()"},
    {"id": "diag.sec.audit_trail_complete", "domain": "security", "name": "审计日志完整", "desc": "权限变更有审计记录", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "检查 audit_log 调用"},
    {"id": "diag.sec.audit_seq_monotonic", "domain": "security", "name": "审计序号单调递增", "desc": "seq 连续无回退", "severity": "warn", "depends_on": ["diag.sec.audit_trail_complete"], "enabled": True, "remediation": "检查 seq 自增"},
    {"id": "diag.sec.no_bypass_routes", "domain": "security", "name": "无绕过路由", "desc": "敏感路由经过权限中间件", "severity": "fatal", "depends_on": ["diag.api.route_completeness"], "enabled": True, "remediation": "审计路由权限"},
    {"id": "diag.sec.confirm_token_validity", "domain": "security", "name": "确认 Token 有效性", "desc": "使用后失效不可重放", "severity": "fail", "depends_on": ["diag.api.confirm_mechanism"], "enabled": True, "remediation": "使用后删除 token"},

    # --- Runtime 域 ---
    {"id": "diag.rt.memory_leak_check", "domain": "runtime", "name": "内存增长检查", "desc": "无界集合在预期范围", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "检查 MAX_* 配置"},
    {"id": "diag.rt.pending_requests", "domain": "runtime", "name": "待处理请求清理", "desc": "无超时 pending", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "定期清理"},
    {"id": "diag.rt.audit_log_size", "domain": "runtime", "name": "审计日志大小", "desc": "条目 <= MAX_AUDIT_ENTRIES", "severity": "info", "depends_on": [], "enabled": True, "remediation": "触发轮转"},
    {"id": "diag.rt.config_validity", "domain": "runtime", "name": "配置有效性", "desc": "配置值在合法范围", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "检查 config 校验"},
    {"id": "diag.rt.plugin_manifest_loaded", "domain": "runtime", "name": "插件 Manifest 加载", "desc": "已加载插件有 Manifest", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "加载时自动注册"},
    {"id": "diag.rt.instance_state_consistency", "domain": "runtime", "name": "实例状态一致性", "desc": "无非法状态组合", "severity": "warn", "depends_on": [], "enabled": True, "remediation": "检查状态转换逻辑"},
]

CHECK_BY_ID = {c["id"]: c for c in CHECKS}

# ============================================================
# 架构不变式规则
# ============================================================

RULES = [
    {"id": "rule.inv.envelope_five_fields", "name": "信封五字段不变式", "invariant": "Envelope 必须含 request_id/kind/target/data/error", "severity": "fatal", "related": ["diag.core.envelope_format", "diag.api.envelope_response"], "remediation": "检查 Envelope 定义"},
    {"id": "rule.inv.credential_local_only", "name": "凭证不出域不变式", "invariant": "凭证操作 Transport 为 local_only", "severity": "fatal", "related": ["diag.core.transport_constraint", "diag.sec.credential_not_exposed"], "remediation": "设置 Transport::local_only()"},
    {"id": "rule.inv.three_tier_security", "name": "三层安全不变式", "invariant": "Outer/Inner/Core 三层, Inner 需认证, Core 需 Owner+确认", "severity": "fatal", "related": ["diag.api.auth_enforcement", "diag.api.confirm_mechanism"], "remediation": "检查 tier 标注"},
    {"id": "rule.inv.selfdeny", "name": "selfdeny 不变式", "invariant": "插件不能卸载自身", "severity": "fail", "related": ["diag.api.selfdeny_rule"], "remediation": "校验 plugin_id != actor_id"},
    {"id": "rule.inv.confirm_once", "name": "确认一次性不变式", "invariant": "confirm_token 使用后失效", "severity": "fail", "related": ["diag.api.confirm_mechanism", "diag.sec.confirm_token_validity"], "remediation": "使用后删除 token"},
    {"id": "rule.inv.perm_catalog_static", "name": "权限目录静态不变式", "invariant": "权限目录编译期确定", "severity": "fail", "related": ["diag.perm.catalog_integrity"], "remediation": "使用 const 定义"},
    {"id": "rule.inv.perm_api_coverage", "name": "权限 API 覆盖不变式", "invariant": "每个 API 有权限覆盖", "severity": "warn", "related": ["diag.perm.api_coverage"], "remediation": "补充权限定义"},
    {"id": "rule.inv.edge_outer_only", "name": "边缘区 Outer 层不变式", "invariant": "网关仅代理 Outer 层", "severity": "fatal", "related": ["diag.edge.blacklist_integrity", "diag.sec.core_api_not_remote"], "remediation": "黑名单覆盖 Inner/Core"},
    {"id": "rule.inv.edge_cache_no_secrets", "name": "缓存无密钥不变式", "invariant": "边缘缓存不存储凭证", "severity": "fatal", "related": ["diag.edge.cache_no_credentials"], "remediation": "拦截敏感 key"},
    {"id": "rule.inv.audit_all_perms", "name": "权限变更全审计不变式", "invariant": "权限操作有审计记录", "severity": "warn", "related": ["diag.sec.audit_trail_complete"], "remediation": "调用 audit_log"},
    {"id": "rule.inv.pair_state_machine", "name": "配对状态机不变式", "invariant": "discover→pairing→paired→offline", "severity": "warn", "related": ["diag.edge.device_pair_state", "diag.core.lan_channel_state"], "remediation": "检查状态转换"},
    {"id": "rule.inv.rate_limit_window", "name": "速率窗口清理不变式", "invariant": "窗口定期清理过期时间戳", "severity": "warn", "related": ["diag.edge.rate_limit_effective"], "remediation": "retain 过期时间戳"},
]

# ============================================================
# 自检执行引擎
# ============================================================

# 模拟的运行时状态（用于演示检查结果）
SIM_STATE = {
    "envelope_ok": True,
    "request_ids": set(),
    "credential_local_only": True,
    "kind_valid": True,
    "lan_state_ok": True,
    "serialize_ok": True,
    "error_prop_ok": True,
    "routes_ok": True,
    "envelope_resp_ok": True,
    "confirm_ok": True,
    "auth_ok": True,
    "selfdeny_ok": True,
    "pagination_ok": True,
    "error_codes_ok": False,  # 模拟一个问题
    "openapi_ok": False,
    "catalog_ok": True,
    "api_coverage_ok": True,
    "level_dist_ok": True,
    "group_ok": True,
    "manifest_ok": True,
    "orphan_ok": True,
    "pending_ok": True,
    "dont_ask_ok": True,
    "sig_only_ok": True,
    "special_owner_ok": True,
    "gw_ok": True,
    "blacklist_ok": True,
    "device_pair_ok": True,
    "pair_code_ok": True,
    "cache_size_ok": True,
    "cache_no_cred_ok": True,
    "rate_limit_ok": True,
    "sync_ok": True,
    "cred_not_exposed_ok": True,
    "core_not_remote_ok": True,
    "token_transport_ok": True,
    "audit_complete_ok": True,
    "audit_seq_ok": True,
    "no_bypass_ok": True,
    "confirm_token_ok": True,
    "mem_ok": True,
    "pending_rt_ok": True,
    "audit_size_ok": True,
    "config_ok": True,
    "manifest_loaded_ok": True,
    "instance_ok": True,
}

# 检查 ID → 状态 key 映射
CHECK_STATE_MAP = {
    "diag.core.envelope_format": "envelope_ok",
    "diag.core.request_id_uniqueness": "request_ids",
    "diag.core.transport_constraint": "credential_local_only",
    "diag.core.kind_validity": "kind_valid",
    "diag.core.lan_channel_state": "lan_state_ok",
    "diag.core.envelope_serialization": "serialize_ok",
    "diag.core.error_propagation": "error_prop_ok",
    "diag.api.route_completeness": "routes_ok",
    "diag.api.envelope_response": "envelope_resp_ok",
    "diag.api.confirm_mechanism": "confirm_ok",
    "diag.api.auth_enforcement": "auth_ok",
    "diag.api.selfdeny_rule": "selfdeny_ok",
    "diag.api.pagination_consistency": "pagination_ok",
    "diag.api.error_codes": "error_codes_ok",
    "diag.api.openapi_schema": "openapi_ok",
    "diag.perm.catalog_integrity": "catalog_ok",
    "diag.perm.api_coverage": "api_coverage_ok",
    "diag.perm.level_distribution": "level_dist_ok",
    "diag.perm.group_completeness": "group_ok",
    "diag.perm.manifest_consistency": "manifest_ok",
    "diag.perm.orphan_grants": "orphan_ok",
    "diag.perm.pending_timeout": "pending_ok",
    "diag.perm.dont_ask_orphans": "dont_ask_ok",
    "diag.perm.signature_only_enforcement": "sig_only_ok",
    "diag.perm.special_owner_only": "special_owner_ok",
    "diag.edge.gateway_status": "gw_ok",
    "diag.edge.blacklist_integrity": "blacklist_ok",
    "diag.edge.device_pair_state": "device_pair_ok",
    "diag.edge.pairing_code_expiry": "pair_code_ok",
    "diag.edge.cache_size": "cache_size_ok",
    "diag.edge.cache_no_credentials": "cache_no_cred_ok",
    "diag.edge.rate_limit_effective": "rate_limit_ok",
    "diag.edge.sync_session_health": "sync_ok",
    "diag.sec.credential_not_exposed": "cred_not_exposed_ok",
    "diag.sec.core_api_not_remote": "core_not_remote_ok",
    "diag.sec.token_transport": "token_transport_ok",
    "diag.sec.audit_trail_complete": "audit_complete_ok",
    "diag.sec.audit_seq_monotonic": "audit_seq_ok",
    "diag.sec.no_bypass_routes": "no_bypass_ok",
    "diag.sec.confirm_token_validity": "confirm_token_ok",
    "diag.rt.memory_leak_check": "mem_ok",
    "diag.rt.pending_requests": "pending_rt_ok",
    "diag.rt.audit_log_size": "audit_size_ok",
    "diag.rt.config_validity": "config_ok",
    "diag.rt.plugin_manifest_loaded": "manifest_loaded_ok",
    "diag.rt.instance_state_consistency": "instance_ok",
}

# 报告历史
_report_history: list[dict] = []
# 调度配置
_schedule = {"enabled": False, "interval_secs": 300, "last_run": None}

def execute_single_check(check: dict) -> dict:
    """执行单条检查"""
    state_key = CHECK_STATE_MAP.get(check["id"], "")
    state_val = SIM_STATE.get(state_key, True)
    elapsed_ms = abs(hash(check["id"])) % 50 + 1  # 1-50ms 模拟

    if state_val is True:
        status = "pass"
        message = f'{check["name"]}: 通过'
        detail = None
    elif state_val is False:
        sev = check["severity"]
        if sev in ("fatal", "fail"):
            status = "fail"
        else:
            status = "warn"
        message = f'{check["name"]}: 未通过 — {check["desc"]}'
        detail = f'状态键 {state_key} 为 False'
    elif isinstance(state_val, set):
        # request_id 唯一性检查
        status = "pass"
        message = f'{check["name"]}: 通过 (近期 {len(state_val)} 个 ID 无重复)'
        detail = None
    else:
        status = "pass"
        message = f'{check["name"]}: 通过'
        detail = None

    return {
        "check_id": check["id"],
        "domain": check["domain"],
        "name": check["name"],
        "status": status,
        "severity": check["severity"],
        "message": message,
        "detail": detail,
        "remediation": check["remediation"],
        "duration_ms": elapsed_ms,
        "skipped_reason": None,
    }


def run_checks(domains: list[str] = None, check_ids: list[str] = None, include_disabled: bool = False) -> dict:
    """执行检查套件"""
    start = time.time()
    results = []
    passed_ids = set()
    failed_ids = set()

    # 筛选
    filtered = []
    for c in CHECKS:
        if not include_disabled and not c["enabled"]:
            continue
        if domains and c["domain"] not in domains:
            continue
        if check_ids and c["id"] not in check_ids:
            continue
        filtered.append(c)

    # 按依赖排序（简单实现：多轮扫描直到无变化）
    sorted_checks = []
    remaining = list(filtered)
    while remaining:
        progress = False
        for c in list(remaining):
            deps = c["depends_on"]
            # 检查依赖是否已处理或在 filtered 中
            deps_in_filtered = [d for d in deps if any(x["id"] == d for x in filtered)]
            deps_resolved = all(d in passed_ids or d in failed_ids or d not in [x["id"] for x in filtered] for d in deps_in_filtered)
            if deps_resolved:
                sorted_checks.append(c)
                remaining.remove(c)
                progress = True
        if not progress:
            # 循环依赖，直接加入
            sorted_checks.extend(remaining)
            break

    for check in sorted_checks:
        # 依赖检查
        dep_failed = any(d in failed_ids for d in check["depends_on"])
        dep_not_run = any(
            d not in passed_ids and d not in failed_ids
            for d in check["depends_on"]
            if any(x["id"] == d for x in filtered)
        )

        if dep_failed:
            result = {
                "check_id": check["id"],
                "domain": check["domain"],
                "name": check["name"],
                "status": "skip",
                "severity": check["severity"],
                "message": "skipped",
                "detail": None,
                "remediation": check["remediation"],
                "duration_ms": 0,
                "skipped_reason": "dependency_failed",
            }
            results.append(result)
            continue

        if dep_not_run:
            result = {
                "check_id": check["id"],
                "domain": check["domain"],
                "name": check["name"],
                "status": "skip",
                "severity": check["severity"],
                "message": "skipped",
                "detail": None,
                "remediation": check["remediation"],
                "duration_ms": 0,
                "skipped_reason": "dependency_not_run",
            }
            results.append(result)
            continue

        # 执行
        result = execute_single_check(check)
        results.append(result)

        if result["status"] == "pass":
            passed_ids.add(check["id"])
        elif result["status"] in ("fail", "error"):
            failed_ids.add(check["id"])

    total_ms = int((time.time() - start) * 1000)

    # 构建报告
    pass_count = sum(1 for r in results if r["status"] == "pass")
    warn_count = sum(1 for r in results if r["status"] == "warn")
    fail_count = sum(1 for r in results if r["status"] == "fail")
    skip_count = sum(1 for r in results if r["status"] == "skip")
    blocking = sum(1 for r in results if r["status"] == "fail" and r["severity"] in ("fatal", "fail"))

    overall = "critical" if blocking > 0 else ("degraded" if fail_count > 0 else ("warning" if warn_count > 0 else "healthy"))

    report_id = f"diag_{int(time.time()):x}"

    # 域统计
    by_domain = {}
    for d in DOMAINS:
        d_results = [r for r in results if r["domain"] == d]
        by_domain[d] = {
            "total": len(d_results),
            "pass": sum(1 for r in d_results if r["status"] == "pass"),
            "warn": sum(1 for r in d_results if r["status"] == "warn"),
            "fail": sum(1 for r in d_results if r["status"] == "fail"),
            "skip": sum(1 for r in d_results if r["status"] == "skip"),
        }

    top_issues = [f'[{r["severity"]}] {r["check_id"]}: {r["message"]}' for r in results if r["status"] in ("fail", "warn")][:5]

    report = {
        "id": report_id,
        "created_at": int(time.time()),
        "overall_status": overall,
        "total": len(results),
        "pass": pass_count,
        "warn": warn_count,
        "fail": fail_count,
        "skip": skip_count,
        "blocking_fail": blocking,
        "by_domain": by_domain,
    }

    summary = {
        "overall_status": overall,
        "total_checks": len(results),
        "pass": pass_count,
        "warn": warn_count,
        "fail": fail_count,
        "skip": skip_count,
        "blocking": blocking,
        "duration_ms": total_ms,
        "top_issues": top_issues,
    }

    # 存入历史
    _report_history.append({"report": report, "summary": summary, "results": results})
    if len(_report_history) > 256:
        _report_history.pop(0)

    _schedule["last_run"] = int(time.time())

    return {
        "report_id": report_id,
        "report": report,
        "summary": summary,
        "total_duration_ms": total_ms,
        "by_domain": {d: {**by_domain[d], "results": [r for r in results if r["domain"] == d]} for d in DOMAINS if d in by_domain},
    }


# ============================================================
# FastAPI 应用
# ============================================================

app = FastAPI(
    title="KCU Launcher REST API — 自检层",
    version="0.1.0",
    description="KCU Launcher for PC — Diagnostics Layer (Self-Check System)\n\n署名: GLM\n许可: GPL-3.0",
)


@app.exception_handler(HTTPException)
async def handler(request: Request, exc: HTTPException):
    if isinstance(exc.detail, dict):
        return JSONResponse(status_code=exc.status_code, content=exc.detail)
    return JSONResponse(status_code=exc.status_code, content=make_envelope("error", error=str(exc.detail)))


# ============================================================
# 自检 API
# ============================================================

@app.get("/api/v1/diagnostics/run")
async def diag_run(domains: str = None, include_disabled: bool = False):
    """执行完整自检"""
    domain_list = domains.split(",") if domains else None
    result = run_checks(domains=domain_list, include_disabled=include_disabled)
    return make_envelope("diagnostics.run", data=result)


@app.get("/api/v1/diagnostics/summary")
async def diag_summary():
    """获取最新报告摘要"""
    if not _report_history:
        return make_envelope("diagnostics.summary", data={"overall_status": "no_data", "message": "尚未执行自检"})
    latest = _report_history[-1]
    return make_envelope("diagnostics.summary", data=latest["summary"])


@app.get("/api/v1/diagnostics/reports")
async def diag_reports():
    """列出所有报告"""
    reports = [{"report": h["report"], "summary": h["summary"]} for h in _report_history]
    return make_envelope("diagnostics.reports", data={"count": len(reports), "reports": reports})


@app.get("/api/v1/diagnostics/report/{report_id}")
async def diag_report(report_id: str):
    """获取指定报告详情"""
    for h in _report_history:
        if h["report"]["id"] == report_id:
            return make_envelope("diagnostics.report", data={
                "report": h["report"],
                "summary": h["summary"],
                "results": h["results"],
                "by_domain": {d: [r for r in h["results"] if r["domain"] == d] for d in DOMAINS},
            })
    return make_envelope("diagnostics.report", error="not_found")


@app.get("/api/v1/diagnostics/checks")
async def diag_checks(domain: str = None):
    """列出所有检查定义"""
    checks = CHECKS
    if domain:
        checks = [c for c in CHECKS if c["domain"] == domain]
    # 域统计
    domain_stats = {}
    for d in DOMAINS:
        d_checks = [c for c in CHECKS if c["domain"] == d]
        domain_stats[d] = {
            "total": len(d_checks),
            "enabled": sum(1 for c in d_checks if c["enabled"]),
            "fatal": sum(1 for c in d_checks if c["severity"] == "fatal"),
            "fail": sum(1 for c in d_checks if c["severity"] == "fail"),
            "warn": sum(1 for c in d_checks if c["severity"] == "warn"),
            "info": sum(1 for c in d_checks if c["severity"] == "info"),
        }
    return make_envelope("diagnostics.checks", data={
        "total": len(checks),
        "domains": domain_stats,
        "checks": checks,
    })


@app.get("/api/v1/diagnostics/checks/{check_id}")
async def diag_check_detail(check_id: str):
    """获取单个检查定义"""
    check = CHECK_BY_ID.get(check_id)
    if not check:
        return make_envelope("diagnostics.check.detail", error="not_found")
    return make_envelope("diagnostics.check.detail", data=check)


@app.post("/api/v1/diagnostics/checks/{check_id}/run")
async def diag_check_run(check_id: str):
    """执行单条检查"""
    check = CHECK_BY_ID.get(check_id)
    if not check:
        return make_envelope("diagnostics.check.run", error="not_found")
    result = execute_single_check(check)
    return make_envelope("diagnostics.check.run", data=result)


@app.get("/api/v1/diagnostics/domains")
async def diag_domains():
    """列出所有检查域"""
    domain_data = []
    for d in DOMAINS:
        d_checks = [c for c in CHECKS if c["domain"] == d]
        domain_data.append({
            "domain": d,
            "total": len(d_checks),
            "enabled": sum(1 for c in d_checks if c["enabled"]),
            "fatal": sum(1 for c in d_checks if c["severity"] == "fatal"),
        })
    return make_envelope("diagnostics.domains", data={"domains": domain_data, "count": len(DOMAINS)})


@app.get("/api/v1/diagnostics/rules")
async def diag_rules():
    """列出所有架构不变式规则"""
    return make_envelope("diagnostics.rules", data={
        "total": len(RULES),
        "fatal": sum(1 for r in RULES if r["severity"] == "fatal"),
        "fail": sum(1 for r in RULES if r["severity"] == "fail"),
        "warn": sum(1 for r in RULES if r["severity"] == "warn"),
        "rules": RULES,
    })


@app.get("/api/v1/diagnostics/rules/{rule_id}")
async def diag_rule_detail(rule_id: str):
    """获取单条规则详情"""
    for r in RULES:
        if r["id"] == rule_id:
            return make_envelope("diagnostics.rule.detail", data=r)
    return make_envelope("diagnostics.rule.detail", error="not_found")


@app.post("/api/v1/diagnostics/rules/validate")
async def diag_rules_validate():
    """执行全部架构不变式验证"""
    results = []
    for rule in RULES:
        # 检查关联的检查是否通过
        related_results = []
        all_pass = True
        for check_id in rule["related"]:
            check = CHECK_BY_ID.get(check_id)
            if check:
                r = execute_single_check(check)
                related_results.append({"check_id": check_id, "status": r["status"]})
                if r["status"] != "pass":
                    all_pass = False

        results.append({
            "rule_id": rule["id"],
            "name": rule["name"],
            "invariant": rule["invariant"],
            "severity": rule["severity"],
            "passed": all_pass,
            "message": "不变式满足" if all_pass else "不变式违反",
            "related_checks": related_results,
            "remediation": rule["remediation"],
        })

    passed = sum(1 for r in results if r["passed"])
    failed = len(results) - passed
    return make_envelope("diagnostics.rules.validate", data={
        "total": len(results),
        "passed": passed,
        "failed": failed,
        "results": results,
    })


@app.get("/api/v1/diagnostics/history")
async def diag_history():
    """检查执行历史"""
    history = []
    for h in _report_history:
        history.append({
            "report_id": h["report"]["id"],
            "created_at": h["report"]["created_at"],
            "overall_status": h["report"]["overall_status"],
            "pass": h["report"]["pass"],
            "warn": h["report"]["warn"],
            "fail": h["report"]["fail"],
            "skip": h["report"]["skip"],
            "duration_ms": h["summary"]["duration_ms"],
        })
    return make_envelope("diagnostics.history", data={"count": len(history), "entries": history})


@app.post("/api/v1/diagnostics/schedule")
async def diag_schedule(request: Request):
    """配置定时自检"""
    body = await request.json()
    _schedule["enabled"] = body.get("enabled", False)
    _schedule["interval_secs"] = body.get("interval_secs", 300)
    return make_envelope("diagnostics.schedule", data={"status": "updated", **_schedule})


@app.get("/api/v1/diagnostics/schedule")
async def diag_schedule_get():
    """获取定时配置"""
    return make_envelope("diagnostics.schedule", data=_schedule)


@app.get("/api/v1/diagnostics/health")
async def diag_health():
    """自检层自身健康状态"""
    total = len(CHECKS)
    enabled = sum(1 for c in CHECKS if c["enabled"])
    fatal = sum(1 for c in CHECKS if c["severity"] == "fatal")
    last_run = _report_history[-1]["report"]["overall_status"] if _report_history else "no_data"
    return make_envelope("diagnostics.health", data={
        "status": "operational",
        "total_checks": total,
        "enabled_checks": enabled,
        "fatal_checks": fatal,
        "rules_count": len(RULES),
        "last_run_status": last_run,
        "report_history_count": len(_report_history),
    })


# ============================================================
# 启动
# ============================================================

if __name__ == "__main__":
    import uvicorn
    print("=" * 60)
    print("KCU Launcher REST API — 自检层 (Diagnostics)")
    print("署名: GLM | 许可: GPL-3.0")
    print("=" * 60)
    print(f"检查定义: {len(CHECKS)} 条, {len(DOMAINS)} 个域")
    print(f"架构规则: {len(RULES)} 条不变式")
    print(f"监听: http://127.0.0.1:9878")
    print(f"API 文档: http://127.0.0.1:9878/docs")
    print("=" * 60)
    uvicorn.run(app, host="127.0.0.1", port=9878, log_level="info")
