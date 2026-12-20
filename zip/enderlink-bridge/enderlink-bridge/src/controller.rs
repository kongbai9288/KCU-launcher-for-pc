//! 状态机：完整对齐陶瓦 `GET /state` 的字段、状态名、`index` / `profile_index` 语义。
//!
//! 启动器按 500ms（后台 15s）轮询 `/state`，每次状态或成员变化 `index` 单调递增，
//! 轮询方应忽略 `index` 未增大的响应。本实现的异常码 0–5 与陶瓦一致，
//! 额外增加 6 = 被房主拒绝（密码/锁定/封禁/版本不一致）。

use crate::handshake::{self, Handshake, HandshakeReply};
use crate::lan::LanScanner;
use crate::proxy::{self, GuestEndpoint};
use crate::room::{self, Room};
use crate::transport::{Announcement, Transport, TransportError};
use crate::{logging, lock, ANONYMOUS_GUEST, ANONYMOUS_HOST, PROTOCOL_VERSION, VENDOR};
use rand::{rngs::OsRng, TryRngCore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// 房间成员类型（JSON 里为 `HOST` / `LOCAL` / `GUEST`）。
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ProfileKind {
    #[serde(rename = "HOST")]
    Host,
    #[serde(rename = "LOCAL")]
    Local,
    #[serde(rename = "GUEST")]
    Guest,
}

/// 房间成员。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub machine_id: String,
    pub name: String,
    pub vendor: String,
    pub kind: ProfileKind,
}

/// NAT 连接难度（陶瓦字段）。EOS 后端自行处理打洞/中继，暂报 `UNKNOWN`。
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Difficulty {
    #[serde(rename = "UNKNOWN")]
    Unknown,
    #[serde(rename = "EASIEST")]
    Easiest,
    #[serde(rename = "SIMPLE")]
    Simple,
    #[serde(rename = "MEDIUM")]
    Medium,
    #[serde(rename = "TOUGH")]
    Tough,
}

impl Difficulty {
    pub fn as_str(self) -> &'static str {
        match self {
            Difficulty::Unknown => "UNKNOWN",
            Difficulty::Easiest => "EASIEST",
            Difficulty::Simple => "SIMPLE",
            Difficulty::Medium => "MEDIUM",
            Difficulty::Tough => "TOUGH",
        }
    }
}

/// 异常类型，数值即 `/state` 里的 `type`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExceptionKind {
    /// 0 无法连接房主
    PingHostFail = 0,
    /// 1 与房主的连接中断
    PingHostRst = 1,
    /// 2 加入方传输层崩溃
    GuestTransportCrash = 2,
    /// 3 房主传输层崩溃
    HostTransportCrash = 3,
    /// 4 房主端 MC 服务器失联
    PingServerRst = 4,
    /// 5 协议错误
    ProtocolError = 5,
    /// 6（扩展）被房主拒绝：密码 / 锁定 / 封禁 / 版本不一致
    Rejected = 6,
}

/// 类型化的状态视图（供 Rust 启动器直接使用；HTTP 层用 [`Controller::state_json`]）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppStateView {
    Waiting,
    HostScanning,
    HostStarting { room: String },
    HostOk { room: String, profiles: Vec<Profile>, profile_index: u64 },
    GuestConnecting { room: String },
    GuestStarting { room: String, difficulty: Difficulty },
    GuestOk { url: String, profiles: Vec<Profile>, profile_index: u64 },
    Exception { kind: ExceptionKind },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateSnapshot {
    pub index: u64,
    pub view: AppStateView,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Waiting,
    HostScanning,
    HostStarting,
    HostOk,
    GuestConnecting,
    GuestStarting,
    GuestOk,
    Exception,
}

struct Inner {
    phase: Phase,
    index: u64,
    profile_index: u64,
    generation: u64,
    room_code: String,
    url: String,
    difficulty: Difficulty,
    exception: ExceptionKind,
    profiles: Vec<Profile>,
    /// 同一设备可能同时开多条 TCP 连接，按 device_id 计数后再决定是否从列表移除。
    guest_connections: HashMap<String, usize>,
}

impl Inner {
    fn new() -> Inner {
        Inner {
            phase: Phase::Waiting,
            index: 1,
            profile_index: 0,
            generation: 0,
            room_code: String::new(),
            url: String::new(),
            difficulty: Difficulty::Unknown,
            exception: ExceptionKind::PingHostFail,
            profiles: Vec::new(),
            guest_connections: HashMap::new(),
        }
    }

    fn touch(&mut self) {
        self.index += 1;
    }
}

/// 控制器配置。
#[derive(Clone, Debug)]
pub struct ControllerConfig {
    /// 手动指定本机 MC 局域网端口（跳过 UDP 组播扫描，便于测试与调试）。
    pub mc_port_override: Option<u16>,
    /// 数据目录（machine-id、日志、锁）。
    pub data_dir: std::path::PathBuf,
    /// 房间码固定值（对应 EnderLink 的 `room_code`）。
    pub default_room_code: Option<String>,
}

impl Default for ControllerConfig {
    fn default() -> ControllerConfig {
        ControllerConfig {
            mc_port_override: None,
            data_dir: lock::data_dir(),
            default_room_code: None,
        }
    }
}

/// 控制器错误（HTTP 层据此决定 200 / 400）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControllerError {
    InvalidRoomCode,
    NotWaiting,
    BadPassword(String),
    Transport(String),
}

impl std::fmt::Display for ControllerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ControllerError::InvalidRoomCode => f.write_str("房间号格式不正确"),
            ControllerError::NotWaiting => f.write_str("当前不在待机状态"),
            ControllerError::BadPassword(s) => write!(f, "房间密码不合法：{s}"),
            ControllerError::Transport(s) => write!(f, "传输层错误：{s}"),
        }
    }
}

/// 联机控制器。用 [`Controller::new`] 拿到 `Arc<Controller>`。
pub struct Controller {
    inner: Arc<Mutex<Inner>>,
    transport: Arc<dyn Transport>,
    room: Arc<Mutex<Option<Room>>>,
    config: ControllerConfig,
    active_cancel: Mutex<Option<Arc<AtomicBool>>>,
    guest_endpoint: Mutex<Option<GuestEndpoint>>,
    machine_id: String,
}

impl Controller {
    pub fn new(transport: Arc<dyn Transport>, config: ControllerConfig) -> Arc<Controller> {
        let _ = std::fs::create_dir_all(&config.data_dir);
        let machine_id = load_machine_id(&config.data_dir);
        Arc::new(Controller {
            inner: Arc::new(Mutex::new(Inner::new())),
            transport,
            room: Arc::new(Mutex::new(None)),
            config,
            active_cancel: Mutex::new(None),
            guest_endpoint: Mutex::new(None),
            machine_id,
        })
    }

    pub fn transport_name(&self) -> &'static str {
        self.transport.name()
    }

    pub fn machine_id(&self) -> &str {
        &self.machine_id
    }

    // ---------------------------------------------------------------- 查询

    pub fn state(&self) -> StateSnapshot {
        let inner = self.inner.lock().unwrap();
        let view = match inner.phase {
            Phase::Waiting => AppStateView::Waiting,
            Phase::HostScanning => AppStateView::HostScanning,
            Phase::HostStarting => AppStateView::HostStarting { room: inner.room_code.clone() },
            Phase::HostOk => AppStateView::HostOk {
                room: inner.room_code.clone(),
                profiles: inner.profiles.clone(),
                profile_index: inner.profile_index,
            },
            Phase::GuestConnecting => AppStateView::GuestConnecting { room: inner.room_code.clone() },
            Phase::GuestStarting => AppStateView::GuestStarting {
                room: inner.room_code.clone(),
                difficulty: inner.difficulty,
            },
            Phase::GuestOk => AppStateView::GuestOk {
                url: inner.url.clone(),
                profiles: inner.profiles.clone(),
                profile_index: inner.profile_index,
            },
            Phase::Exception => AppStateView::Exception { kind: inner.exception },
        };
        StateSnapshot { index: inner.index, view }
    }

    /// 与陶瓦 `GET /state` 完全同形的 JSON。
    pub fn state_json(&self) -> Value {
        let inner = self.inner.lock().unwrap();
        let index = inner.index;
        match inner.phase {
            Phase::Waiting => json!({"state": "waiting", "index": index}),
            Phase::HostScanning => json!({"state": "host-scanning", "index": index}),
            Phase::HostStarting => json!({"state": "host-starting", "index": index, "room": inner.room_code.clone()}),
            Phase::HostOk => json!({
                "state": "host-ok", "index": index, "room": inner.room_code.clone(),
                "profile_index": inner.profile_index, "profiles": inner.profiles.clone(),
            }),
            Phase::GuestConnecting => json!({"state": "guest-connecting", "index": index, "room": inner.room_code.clone()}),
            Phase::GuestStarting => json!({
                "state": "guest-starting", "index": index, "room": inner.room_code.clone(),
                "difficulty": inner.difficulty.as_str(),
            }),
            Phase::GuestOk => json!({
                "state": "guest-ok", "index": index, "url": inner.url.clone(),
                "profile_index": inner.profile_index, "profiles": inner.profiles.clone(),
            }),
            Phase::Exception => json!({
                "state": "exception", "index": index, "type": inner.exception as u8,
            }),
        }
    }

    // ---------------------------------------------------------------- 控制接口

    /// 房主开房。非 `waiting` 时静默忽略（与陶瓦 `GET /state/scanning` 一致，仍返回 200）。
    pub fn host(
        self: &Arc<Self>,
        room_code: Option<String>,
        player: Option<String>,
        password: Option<String>,
    ) {
        if self.phase() != Phase::Waiting {
            return;
        }
        let (generation, cancel) = self.new_task();
        self.set_phase(Phase::HostScanning, |inner| {
            inner.room_code.clear();
            inner.url.clear();
            inner.profiles.clear();
            inner.guest_connections.clear();
        });

        let controller = Arc::clone(self);
        thread::spawn(move || {
            if let Err(e) = run_host(controller.clone(), generation, cancel, room_code, player, password) {
                logging::error("Controller", &format!("开房失败：{e}"));
                if controller.is_current(generation) {
                    controller.set_exception(ExceptionKind::HostTransportCrash);
                }
            }
        });
    }

    /// 加入房间。房间号非法或当前非 `waiting` 时返回错误（HTTP 层映射为 400）。
    pub fn join(
        self: &Arc<Self>,
        room_input: &str,
        player: Option<String>,
        password: Option<String>,
    ) -> Result<(), ControllerError> {
        let code = Room::normalize_code(room_input).ok_or(ControllerError::InvalidRoomCode)?;
        if self.phase() != Phase::Waiting {
            return Err(ControllerError::NotWaiting);
        }

        let (generation, cancel) = self.new_task();
        self.set_phase(Phase::GuestConnecting, |inner| {
            inner.room_code = code.clone();
            inner.url.clear();
            inner.profiles.clear();
            inner.guest_connections.clear();
        });

        let controller = Arc::clone(self);
        thread::spawn(move || {
            if let Err(e) = run_guest(controller.clone(), generation, cancel, code, player, password) {
                logging::error("Controller", &format!("加入失败：{e}"));
                if controller.is_current(generation) {
                    let kind = match e {
                        JoinError::Rejected(_) => ExceptionKind::Rejected,
                        JoinError::NotFound => ExceptionKind::PingHostFail,
                        JoinError::Transport(_) => ExceptionKind::GuestTransportCrash,
                        JoinError::Protocol(_) => ExceptionKind::ProtocolError,
                    };
                    controller.set_exception(kind);
                }
            }
        });
        Ok(())
    }

    /// 返回待机（对应 `GET /state/ide`）。
    pub fn reset(&self) {
        if let Some(cancel) = self.active_cancel.lock().unwrap().take() {
            cancel.store(true, Ordering::Relaxed);
        }
        // 先释放加入端代理（会停掉组播公告与监听），再切状态。
        self.guest_endpoint.lock().unwrap().take();

        let mut inner = self.inner.lock().unwrap();
        inner.generation += 1;
        inner.phase = Phase::Waiting;
        inner.room_code.clear();
        inner.url.clear();
        inner.profiles.clear();
        inner.guest_connections.clear();
        inner.profile_index += 1;
        inner.touch();
        drop(inner);
        *self.room.lock().unwrap() = None;
        logging::info("Controller", "已返回待机状态");
    }

    // ---------------------------------------------------------------- 房间管理（扩展接口）

    pub fn set_room_password(&self, password: Option<&str>) -> Result<(), ControllerError> {
        let mut guard = self.room.lock().unwrap();
        let room = guard.as_mut().ok_or(ControllerError::NotWaiting)?;
        room.set_password(password).map_err(|e| ControllerError::BadPassword(e.to_string()))
    }

    pub fn set_room_locked(&self, locked: bool) -> Result<(), ControllerError> {
        let mut guard = self.room.lock().unwrap();
        let room = guard.as_mut().ok_or(ControllerError::NotWaiting)?;
        if locked { room.lock() } else { room.unlock() }
        Ok(())
    }

    pub fn ban(&self, device_id: &str) -> Result<(), ControllerError> {
        let mut guard = self.room.lock().unwrap();
        guard.as_mut().ok_or(ControllerError::NotWaiting)?.ban(device_id);
        Ok(())
    }

    pub fn unban(&self, device_id: &str) -> Result<(), ControllerError> {
        let mut guard = self.room.lock().unwrap();
        guard.as_mut().ok_or(ControllerError::NotWaiting)?.unban(device_id);
        Ok(())
    }

    pub fn room_code(&self) -> Option<String> {
        self.room.lock().unwrap().as_ref().map(|r| r.code.clone())
    }

    // ---------------------------------------------------------------- 内部状态变更

    fn phase(&self) -> Phase {
        self.inner.lock().unwrap().phase
    }

    fn is_current(&self, generation: u64) -> bool {
        self.inner.lock().unwrap().generation == generation
    }

    fn new_task(&self) -> (u64, Arc<AtomicBool>) {
        let mut guard = self.active_cancel.lock().unwrap();
        if let Some(old) = guard.take() {
            old.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *guard = Some(Arc::clone(&cancel));
        let mut inner = self.inner.lock().unwrap();
        inner.generation += 1;
        (inner.generation, cancel)
    }

    fn set_phase<F: FnOnce(&mut Inner)>(&self, phase: Phase, update: F) {
        let mut inner = self.inner.lock().unwrap();
        inner.phase = phase;
        update(&mut inner);
        inner.touch();
    }

    fn set_exception(&self, kind: ExceptionKind) {
        let mut inner = self.inner.lock().unwrap();
        inner.phase = Phase::Exception;
        inner.exception = kind;
        inner.touch();
        logging::warn("Controller", &format!("进入异常状态，type={}", kind as u8));
    }

    fn set_host_ok(&self, room_code: &str, host: Profile) {
        self.set_phase(Phase::HostOk, |inner| {
            inner.room_code = room_code.to_string();
            inner.profiles = vec![host];
            inner.profile_index += 1;
        });
    }

    fn set_guest_ok(&self, url: String, local: Profile) {
        self.set_phase(Phase::GuestOk, |inner| {
            inner.url = url;
            inner.profiles = vec![local];
            inner.profile_index += 1;
        });
    }

    fn set_guest_starting(&self, room_code: &str, difficulty: Difficulty) {
        self.set_phase(Phase::GuestStarting, |inner| {
            inner.room_code = room_code.to_string();
            inner.difficulty = difficulty;
        });
    }

    fn add_guest(&self, profile: Profile) {
        let mut inner = self.inner.lock().unwrap();
        let count = inner.guest_connections.entry(profile.machine_id.clone()).or_insert(0);
        *count += 1;
        if *count == 1 {
            inner.profiles.retain(|p| p.machine_id != profile.machine_id);
            inner.profiles.push(profile);
            inner.profile_index += 1;
            inner.touch();
        }
    }

    fn remove_guest(&self, machine_id: &str) {
        let mut inner = self.inner.lock().unwrap();
        let remove = match inner.guest_connections.get_mut(machine_id) {
            Some(count) => {
                *count = count.saturating_sub(1);
                *count == 0
            }
            None => true,
        };
        if remove {
            inner.guest_connections.remove(machine_id);
            let before = inner.profiles.len();
            inner.profiles.retain(|p| p.machine_id != machine_id);
            if inner.profiles.len() != before {
                inner.profile_index += 1;
                inner.touch();
            }
        }
    }
}

// -------------------------------------------------------------------- 后台流程

#[derive(Debug)]
enum JoinError {
    Rejected(String),
    NotFound,
    Transport(String),
    Protocol(String),
}

impl std::fmt::Display for JoinError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JoinError::Rejected(s) => write!(f, "被房主拒绝：{s}"),
            JoinError::NotFound => f.write_str("找不到房间"),
            JoinError::Transport(s) => write!(f, "传输层错误：{s}"),
            JoinError::Protocol(s) => write!(f, "协议错误：{s}"),
        }
    }
}

impl From<TransportError> for JoinError {
    fn from(e: TransportError) -> JoinError {
        match e {
            TransportError::NotFound | TransportError::Timeout => JoinError::NotFound,
            other => JoinError::Transport(other.to_string()),
        }
    }
}

fn run_host(
    controller: Arc<Controller>,
    generation: u64,
    cancel: Arc<AtomicBool>,
    room_code: Option<String>,
    player: Option<String>,
    password: Option<String>,
) -> Result<(), String> {
    // 1. 找本机「对局域网开放」的 MC 端口。
    let mc_port = match controller.config.mc_port_override {
        Some(port) => port,
        None => {
            let scan_cancel = Arc::new(AtomicBool::new(false));
            let scanner = LanScanner::spawn(Arc::clone(&scan_cancel))
                .map_err(|e| format!("无法启动局域网扫描：{e}"))?;
            logging::info("Controller", "等待房主在游戏中「对局域网开放」世界…");
            let mut port = None;
            for _ in 0..1500 {
                if !controller.is_current(generation) || cancel.load(Ordering::Relaxed) {
                    return Ok(());
                }
                if let Some(p) = scanner.ports().first() {
                    port = Some(*p);
                    break;
                }
                thread::sleep(Duration::from_millis(200));
            }
            drop(scanner);
            port.ok_or_else(|| "等待本机 Minecraft 局域网世界超时".to_string())?
        }
    };
    logging::info("Controller", &format!("检测到本机 MC 局域网端口：{mc_port}"));

    // 2. 准备房间。
    let code = room_code.or_else(|| controller.config.default_room_code.clone());
    let mut room = match code {
        Some(c) => Room::from_code(&c).ok_or_else(|| "指定的房间号不合法".to_string())?,
        None => Room::generate(),
    };
    if let Some(p) = password.as_deref() {
        room.set_password(Some(p)).map_err(|e| e.to_string())?;
    }
    *controller.room.lock().unwrap() = Some(room.clone());
    controller.set_phase(Phase::HostStarting, |inner| {
        inner.room_code = room.code.clone();
    });

    // 3. 发布 Lobby（只放 SHA-256 哈希、版本、是否需要密码）。
    let announcement = Announcement {
        lobby_key: room.lobby_key(),
        version: PROTOCOL_VERSION.to_string(),
        has_password: room.password.is_some(),
        room_code: room.code.clone(),
    };
    let mut handle = controller
        .transport
        .host(&announcement)
        .map_err(|e| e.to_string())?;

    let host_profile = Profile {
        machine_id: controller.machine_id.clone(),
        name: player.unwrap_or_else(|| ANONYMOUS_HOST.to_string()),
        vendor: VENDOR.to_string(),
        kind: ProfileKind::Host,
    };
    controller.set_host_ok(&room.code, host_profile);
    logging::info("Controller", &format!("房间已就绪：{}（端口 {mc_port}）", room.code));

    // 4. 接受隧道；每条隧道独立线程（对应 EnderLink 的「每条 TCP 连接一个 channel」）。
    while controller.is_current(generation) && !cancel.load(Ordering::Relaxed) {
        match handle.accept() {
            Ok(Some((_peer, tunnel))) => {
                let controller = Arc::clone(&controller);
                let generation2 = generation;
                thread::spawn(move || {
                    handle_host_tunnel(controller, generation2, tunnel, mc_port);
                });
            }
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                logging::error("Controller", &format!("房主传输层异常：{e}"));
                if controller.is_current(generation) {
                    controller.set_exception(ExceptionKind::HostTransportCrash);
                }
                break;
            }
        }
    }
    handle.close();
    Ok(())
}

fn handle_host_tunnel(controller: Arc<Controller>, generation: u64, mut tunnel: crate::transport::BoxedDuplex, mc_port: u16) {
    let handshake: Handshake = match handshake::read_message(&mut tunnel) {
        Ok(v) => v,
        Err(e) => {
            logging::warn("Controller", &format!("隧道握手读取失败：{e}"));
            let _ = tunnel.shutdown();
            return;
        }
    };

    let reply = {
        let guard = controller.room.lock().unwrap();
        match guard.as_ref() {
            Some(room) => handshake::verify(&handshake, room),
            None => HandshakeReply::reject(handshake::RejectReason::WrongRoom),
        }
    };

    if handshake::write_message(&mut tunnel, &reply).is_err() {
        return;
    }
    if !reply.accepted {
        logging::info(
            "Controller",
            &format!(
                "拒绝 {} 加入：{}",
                handshake.player_name,
                reply.reason.as_deref().unwrap_or("unknown")
            ),
        );
        let _ = tunnel.shutdown();
        return;
    }

    let profile = Profile {
        machine_id: handshake.device_id.clone(),
        name: handshake.player_name.clone(),
        vendor: VENDOR.to_string(),
        kind: ProfileKind::Guest,
    };
    controller.add_guest(profile);
    logging::info("Controller", &format!("{} 加入了房间", handshake.player_name));

    proxy::forward_guest_to_mc(mc_port, tunnel);

    controller.remove_guest(&handshake.device_id);
    if controller.is_current(generation) {
        logging::info("Controller", &format!("{} 离开了房间", handshake.player_name));
    }
}

fn run_guest(
    controller: Arc<Controller>,
    generation: u64,
    cancel: Arc<AtomicBool>,
    code: String,
    player: Option<String>,
    password: Option<String>,
) -> Result<(), JoinError> {
    controller.set_guest_starting(&code, Difficulty::Unknown);
    let lobby_key = room::hex(&room::sha256(code.as_bytes()));

    let hs = Handshake::new(
        &code,
        player.as_deref().unwrap_or(ANONYMOUS_GUEST),
        password.as_deref(),
        "offline-uuid",
        &controller.machine_id,
    );

    // 先探测一次，确认房间存在且被接受（对应陶瓦 guest-connecting → guest-starting）。
    let (_peer, mut probe) = controller
        .transport
        .join(&lobby_key, Duration::from_secs(15))?;
    handshake::write_message(&mut probe, &hs)
        .map_err(|e| JoinError::Protocol(e.to_string()))?;
    let reply: HandshakeReply = handshake::read_message(&mut probe)
        .map_err(|e| JoinError::Protocol(e.to_string()))?;
    drop(probe);
    if !reply.accepted {
        let reason = reply
            .reason
            .as_deref()
            .and_then(handshake::RejectReason::from_code)
            .map(|r| r.display())
            .unwrap_or("未知原因")
            .to_string();
        logging::warn("Controller", &format!("房主拒绝加入：{reason}"));
        return Err(JoinError::Rejected(reason));
    }

    if !controller.is_current(generation) || cancel.load(Ordering::Relaxed) {
        return Ok(());
    }

    let on_error: Arc<dyn Fn(String) + Send + Sync> = {
        let controller = Arc::clone(&controller);
        Arc::new(move |message| {
            logging::error("Controller", &format!("加入端代理异常：{message}"));
            if controller.is_current(generation) {
                controller.set_exception(ExceptionKind::PingHostRst);
            }
        })
    };

    let endpoint = GuestEndpoint::spawn(
        Arc::clone(&controller.transport),
        lobby_key,
        hs,
        Arc::clone(&cancel),
        on_error,
    )
    .map_err(|e| JoinError::Transport(e.to_string()))?;

    let url = endpoint.url();
    *controller.guest_endpoint.lock().unwrap() = Some(endpoint);

    let local = Profile {
        machine_id: controller.machine_id.clone(),
        name: player.unwrap_or_else(|| ANONYMOUS_GUEST.to_string()),
        vendor: VENDOR.to_string(),
        kind: ProfileKind::Local,
    };
    controller.set_guest_ok(url.clone(), local);
    logging::info("Controller", &format!("加入成功，直连地址：{url}"));
    Ok(())
}

/// 稳定的设备标识（写入数据目录，用于封禁与成员去重）。
fn load_machine_id(data_dir: &std::path::Path) -> String {
    let path = data_dir.join("machine-id");
    if let Ok(content) = std::fs::read_to_string(&path) {
        let trimmed = content.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let mut bytes = [0u8; 16];
    OsRng.try_fill_bytes(&mut bytes).unwrap_or_else(|_| bytes.fill(0));
    let id = room::hex(&bytes);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, &id);
    id
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn check<T: Send + Sync>() {}
    check::<Controller>();
}
