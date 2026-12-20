#!/bin/bash
# KCU Launcher REST API 测试脚本
# 署名: GLM

set -e

BASE_URL="http://127.0.0.1:9876/api/v1"
PASS=0
FAIL=0

echo "========================================"
echo "KCU Launcher REST API 测试"
echo "署名: GLM"
echo "========================================"
echo ""

# 测试函数
test_get() {
    local name="$1"
    local path="$2"
    local expected_status="${3:-200}"
    
    local response
    response=$(curl -s -w "\n%{http_code}" "${BASE_URL}${path}")
    local status=$(echo "$response" | tail -1)
    local body=$(echo "$response" | sed '$d')
    
    if [ "$status" = "$expected_status" ]; then
        echo "[PASS] $name (HTTP $status)"
        PASS=$((PASS + 1))
    else
        echo "[FAIL] $name (期望 $expected_status, 实际 $status)"
        echo "       响应: $body"
        FAIL=$((FAIL + 1))
    fi
}

test_post() {
    local name="$1"
    local path="$2"
    local data="$3"
    local expected_status="${4:-201}"
    
    local response
    response=$(curl -s -w "\n%{http_code}" -X POST "${BASE_URL}${path}" \
        -H "Content-Type: application/json" \
        -d "$data")
    local status=$(echo "$response" | tail -1)
    local body=$(echo "$response" | sed '$d')
    
    if [ "$status" = "$expected_status" ]; then
        echo "[PASS] $name (HTTP $status)"
        PASS=$((PASS + 1))
    else
        echo "[FAIL] $name (期望 $expected_status, 实际 $status)"
        echo "       响应: $body"
        FAIL=$((FAIL + 1))
    fi
    echo "$body"
}

test_delete() {
    local name="$1"
    local path="$2"
    local expected_status="${3:-200}"
    
    local response
    response=$(curl -s -w "\n%{http_code}" -X DELETE "${BASE_URL}${path}")
    local status=$(echo "$response" | tail -1)
    
    if [ "$status" = "$expected_status" ]; then
        echo "[PASS] $name (HTTP $status)"
        PASS=$((PASS + 1))
    else
        echo "[FAIL] $name (期望 $expected_status, 实际 $status)"
        FAIL=$((FAIL + 1))
    fi
}

echo "--- 系统 API ---"
test_get "系统信息" "/system/info"
test_get "健康检查" "/system/health"
test_get "系统统计" "/system/stats"
test_get "诊断信息" "/system/diagnostics"
echo ""

echo "--- 实例管理 API ---"
test_post "创建实例" "/instances" '{"name":"test-instance","version":"1.0"}'
test_get "列出实例" "/instances"
test_get "实例详情" "/instances/test-instance"
echo ""

echo "--- 插件管理 API ---"
test_get "插件列表" "/plugins"
test_get "API目录" "/plugins/catalog"
test_post "加载插件" "/plugins/load" '{"plugin_id":"helper","name":"Helper","version":"1.0.0"}'
test_get "插件详情" "/plugins/helper"
test_get "插件API" "/plugins/helper/apis"
echo ""

echo "--- 下载管理 API ---"
test_get "下载历史" "/downloads"
test_post "创建下载" "/downloads" '{"url":"https://example.com/file.zip","filename":"file.zip"}'
test_get "下载源列表" "/downloads/sources"
echo ""

echo "--- 更新管理 API ---"
test_get "检查更新" "/updates/check"
test_get "更新策略" "/updates/policy"
echo ""

echo "--- 配置管理 API ---"
test_get "读取配置" "/config"
test_get "外观设置" "/config/appearance"
test_get "区域设置" "/config/region"
echo ""

echo "--- AI 网关 API ---"
test_post "AI对话" "/ai/chat" '{"message":"你好","session_id":""}'
test_get "AI会话列表" "/ai/sessions"
test_post "创建AI会话" "/ai/sessions" '{"title":"测试会话","model":"default"}'
echo ""

echo "--- 搜索 API ---"
test_get "全局搜索" "/search?q=test"
test_get "过滤器列表" "/search/filters"
echo ""

echo "--- 通知 API ---"
test_get "通知列表" "/notices"
echo ""

echo "--- 世界编辑器 API ---"
test_get "项目列表" "/world/projects"
test_post "创建项目" "/world/projects" '{"name":"test-world"}'
echo ""

echo "--- 确认机制测试 ---"
# 删除实例需要确认
response=$(curl -s -w "\n%{http_code}" -X DELETE "${BASE_URL}/instances/test-instance" 2>/dev/null || true)
status=$(echo "$response" | tail -1)
if [ "$status" = "409" ]; then
    echo "[PASS] 确认机制 - 首次请求返回409"
    PASS=$((PASS + 1))
    # 提取 confirm_token
    token=$(echo "$response" | sed '$d' | python3 -c "import sys,json; print(json.load(sys.stdin).get('detail',{}).get('confirm_token',''))" 2>/dev/null || echo "")
    if [ -n "$token" ] && [ "$token" != "" ]; then
        echo "[PASS] 确认机制 - 获取到 confirm_token"
        PASS=$((PASS + 1))
    fi
else
    echo "[FAIL] 确认机制 - 期望409, 实际 $status"
    FAIL=$((FAIL + 1))
fi
echo ""

echo "========================================"
echo "测试结果: $PASS 通过, $FAIL 失败"
echo "========================================"

if [ $FAIL -gt 0 ]; then
    exit 1
fi
