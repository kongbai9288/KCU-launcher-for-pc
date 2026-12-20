//! 真实 EOS 传输后端（`--features eos`）。
//!
//! # 实现方式
//!
//! - FFI 定义来自 [`eos_sys`](https://crates.io/crates/eos-sys) 的预生成绑定，
//!   已与 Epic SDK **v1.20.1.2** 的 `*_API_LATEST` 常量逐一核对。
//! - SDK 本体**不进工程、不进交付包**：编译时用 `EOS_SDK_DIR` 指向本机 SDK 目录，
//!   运行时把 `libEOSSDK-Linux-Shipping.so` / `EOSSDK-Win64-Shipping.dll` 放到可执行文件旁边。
//! - EOS SDK 不是线程安全的：**所有 EOS 调用都在单一 pump 线程上执行**（包括
//!   `EOS_Platform_Tick`）。其他线程只往命令 / 出站 / 收包队列里放数据。
//! - 异步回调由 `EOS_Platform_Tick` 在 pump 线程上触发，回调通过 `ClientData`
//!   拿到 `Arc<Slot<T>>` 回填结果；链式操作（登录失败建号、开房后写属性、
//!   搜索后取房主）都在回调里继续发起，始终不离开 pump 线程。
//!
//! # 与 EnderLink 的对应
//!
//! | EnderLink (C++) | 这里 |
//! |---|---|
//! | `InitEos` / `StartDeviceLogin` | `initialize` / `anonymous_login` |
//! | `UpdateHosting` / `UpdateLobbyAttributes` | `create_lobby`（`mch` = `SHA-256(房间号)`） |
//! | `StartSearch` / `OnSearchDone` | `find_lobby` |
//! | `SendPacket` / `ReceivePackets` | `send_packet` / pump 收包分发 |
//! | channel 1..127、包 ≤ 1170 字节、可靠有序 | 同 |
//!
//! 两端都是本程序，因此隧道内跑的是项目自己的 `handshake.rs` 协议，
//! 不需要 EnderLink 的 `O/D/C/R` 帧头；Lobby 里仍**只放房间号哈希**，不放明文。

use super::{Announcement, BoxedDuplex, Duplex, HostHandle, PeerInfo, Transport, TransportError};
use crate::config::EosConfig;
use eos_sys as sys;
use std::collections::{HashMap, VecDeque};

// eos-sys 0.1.1 的预生成绑定遗漏了 EOS_GetVersion，但 SDK 动态库确实导出了该符号
// （`nm -D` 可见 `EOS_GetVersion@@EOSSDK`）。这里手动补一条 extern 声明，
// 链接由 build.rs 的 `rustc-link-lib` 配置负责。
unsafe extern "C" {
    fn EOS_GetVersion() -> *const c_char;
}
use std::ffi::{c_char, c_void, CStr, CString};
use std::io::{self, Read, Write};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const SOCKET_NAME: &[u8] = b"enderlink";
const BUCKET_ID: &str = "enderlink:1";
const MAX_PACKET: usize = sys::EOS_P2P_MAX_PACKET_SIZE as usize;
const OUT_QUEUE_MAX: usize = 8 * 1024 * 1024;
const LOGIN_TIMEOUT: Duration = Duration::from_secs(40);
const LOBBY_TIMEOUT: Duration = Duration::from_secs(20);

fn ok(result: sys::EOS_EResult) -> bool {
    result == sys::EOS_EResult_EOS_Success
}

fn result_str(result: sys::EOS_EResult) -> String {
    unsafe {
        let p = sys::EOS_EResult_ToString(result);
        if p.is_null() {
            return format!("EOS 错误码 {result}");
        }
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

fn puid_str(id: sys::EOS_ProductUserId) -> String {
    if id.is_null() {
        return String::new();
    }
    let mut buf = [0 as c_char; 33];
    let mut len: i32 = buf.len() as i32;
    let r = unsafe { sys::EOS_ProductUserId_ToString(id, buf.as_mut_ptr(), &mut len) };
    if !ok(r) {
        return String::new();
    }
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn cstring(s: &str) -> CString {
    CString::new(s).unwrap_or_else(|_| CString::new("enderlink-bridge").unwrap())
}

// ---------------------------------------------------------------------------
// 一次性结果槽：调用线程等待，pump 线程的回调回填
// ---------------------------------------------------------------------------

struct Slot<T> {
    value: Mutex<Option<Result<T, String>>>,
    cv: Condvar,
}

impl<T> Slot<T> {
    fn new() -> Arc<Self> {
        Arc::new(Slot {
            value: Mutex::new(None),
            cv: Condvar::new(),
        })
    }

    fn put(&self, value: Result<T, String>) {
        *self.value.lock().unwrap() = Some(value);
        self.cv.notify_all();
    }

    fn wait(&self, timeout: Duration) -> Result<T, String> {
        let deadline = Instant::now() + timeout;
        let mut guard = self.value.lock().unwrap();
        loop {
            if let Some(v) = guard.take() {
                return v;
            }
            let left = deadline
                .checked_duration_since(Instant::now())
                .unwrap_or_default();
            if left.is_zero() {
                return Err("EOS 操作超时".to_string());
            }
            guard = self.cv.wait_timeout(guard, left).unwrap().0;
        }
    }
}

/// 把 `Arc<Slot<T>>` 交给 EOS 回调（放入 ClientData）。
fn slot_ptr<T>(slot: &Arc<Slot<T>>) -> *mut c_void {
    Arc::into_raw(Arc::clone(slot)) as *const c_void as *mut c_void
}

/// 从 ClientData 取回 `Arc<Slot<T>>`（与 `slot_ptr` 配对）。
unsafe fn take_slot<T>(client_data: *mut c_void) -> Arc<Slot<T>> {
    Arc::from_raw(client_data as *const Slot<T>)
}

// ---------------------------------------------------------------------------
// pump 线程独占的 EOS 状态
// ---------------------------------------------------------------------------

/// 需要长期存活、被 SDK 持有指针的 C 字符串。
struct Strings {
    product_name: CString,
    product_version: CString,
    product_id: CString,
    sandbox_id: CString,
    deployment_id: CString,
    client_id: CString,
    client_secret: CString,
    cache_dir: CString,
    display_name: CString,
    bucket: CString,
    device_model: CString,
}

struct PumpState {
    platform: sys::EOS_HPlatform,
    connect: sys::EOS_HConnect,
    p2p: sys::EOS_HP2P,
    lobby: sys::EOS_HLobby,
    socket: sys::EOS_P2P_SocketId,
    self_id: sys::EOS_ProductUserId,
    self_str: String,
    logged_in: bool,
    hosting: bool,
    lobby_id: Option<CString>,
    notify_registered: bool,
    strings: Box<Strings>,
}

struct PumpCell(std::cell::UnsafeCell<Option<PumpState>>);
// 只在 pump 线程上访问；其他线程只通过 Runtime 的线程安全队列交互。
unsafe impl Sync for PumpCell {}

static PUMP: PumpCell = PumpCell(std::cell::UnsafeCell::new(None));

fn pump() -> &'static mut PumpState {
    unsafe {
        (*PUMP.0.get())
            .as_mut()
            .expect("EOS pump 状态未初始化")
    }
}

// ---------------------------------------------------------------------------
// Runtime：线程安全的队列 + pump 线程
// ---------------------------------------------------------------------------

enum Cmd {
    Login(Arc<Slot<String>>),
    CreateLobby(Announcement, Arc<Slot<()>>),
    DestroyLobby(Arc<Slot<()>>),
    FindLobby(String, Arc<Slot<String>>),
}

struct Pending {
    peer: String,
    channel: u8,
    data: Vec<u8>,
}

struct Outgoing {
    peer: String,
    channel: u8,
    data: Vec<u8>,
}

pub struct EosRuntime {
    config: EosConfig,
    cmds: Mutex<VecDeque<Cmd>>,
    cmd_cv: Condvar,
    channels: Mutex<HashMap<u8, Arc<Incoming>>>,
    pending: Mutex<VecDeque<Pending>>,
    outgoing: Mutex<VecDeque<Outgoing>>,
    out_bytes: AtomicUsize,
    out_cv: Condvar,
    out_lock: Mutex<()>,
    started: AtomicBool,
    start_lock: Mutex<()>,
    shutdown: AtomicBool,
    thread: Mutex<Option<thread::JoinHandle<()>>>,
}

static RUNTIME: OnceLock<Arc<EosRuntime>> = OnceLock::new();

impl EosRuntime {
    pub fn instance(config: &EosConfig) -> Arc<EosRuntime> {
        Arc::clone(RUNTIME.get_or_init(|| Arc::new(EosRuntime::new(config.clone()))))
    }

    fn new(config: EosConfig) -> EosRuntime {
        EosRuntime {
            config,
            cmds: Mutex::new(VecDeque::new()),
            cmd_cv: Condvar::new(),
            channels: Mutex::new(HashMap::new()),
            pending: Mutex::new(VecDeque::new()),
            outgoing: Mutex::new(VecDeque::new()),
            out_bytes: AtomicUsize::new(0),
            out_cv: Condvar::new(),
            out_lock: Mutex::new(()),
            started: AtomicBool::new(false),
            start_lock: Mutex::new(()),
            shutdown: AtomicBool::new(false),
            thread: Mutex::new(None),
        }
    }

    pub fn config(&self) -> &EosConfig {
        &self.config
    }

    /// `EOS_Initialize` + `EOS_Platform_Create`，然后启动 pump 线程。
    ///
    /// 关键：EOS SDK 内部依赖线程局部状态，**初始化与所有后续调用必须在同一线程**。
    /// 因此把初始化逻辑放进 pump 线程执行，主线程只通过 Slot 等待其完成。
    fn initialize(&self) -> Result<(), TransportError> {
        if self.started.load(Ordering::Acquire) {
            return Ok(());
        }
        let _guard = self.start_lock.lock().unwrap();
        if self.started.load(Ordering::Acquire) {
            return Ok(());
        }

        // EosTransport::new / selftest 都通过 instance() 获取 Runtime，RUNTIME 必然已设置。
        let rt = Arc::clone(RUNTIME.get().ok_or_else(|| {
            TransportError::NotReady("EOS Runtime 尚未注册（请通过 EosTransport::new 创建）".into())
        })?);

        let ready = Arc::new(Slot::new());
        let ready_in_thread = Arc::clone(&ready);
        let handle = thread::Builder::new()
            .name("eos-pump".into())
            .spawn(move || {
                match init_platform(&rt) {
                    Ok(()) => {
                        ready_in_thread.put(Ok(()));
                        pump_loop(rt);
                    }
                    Err(e) => ready_in_thread.put(Err(e.to_string())),
                }
            })
            .map_err(|e| TransportError::NotReady(format!("无法启动 EOS pump 线程：{e}")))?;
        *self.thread.lock().unwrap() = Some(handle);

        ready.wait(Duration::from_secs(30)).map_err(|e| {
            TransportError::NotReady(format!("EOS 初始化等待失败：{e}"))
        })?;
        Ok(())
    }

    /// 匿名设备登录；返回本机 ProductUserId。已登录则直接复用。
    fn anonymous_login(&self) -> Result<String, TransportError> {
        self.initialize()?;
        if pump().logged_in {
            return Ok(pump().self_str.clone());
        }
        // 失败按 5 / 10 / 20 秒退避重试，与 EnderLink 一致。
        let mut last = "登录未开始".to_string();
        for delay in [0u64, 5, 10, 20] {
            if delay > 0 {
                thread::sleep(Duration::from_secs(delay));
            }
            let slot = Slot::new();
            self.submit(Cmd::Login(Arc::clone(&slot)));
            match slot.wait(LOGIN_TIMEOUT) {
                Ok(id) => return Ok(id),
                Err(e) => last = e,
            }
            if pump().logged_in {
                return Ok(pump().self_str.clone());
            }
        }
        Err(TransportError::NotReady(format!("EOS 匿名登录失败：{last}")))
    }

    fn create_lobby(&self, announcement: &Announcement) -> Result<(), TransportError> {
        let slot = Slot::new();
        self.submit(Cmd::CreateLobby(announcement.clone(), Arc::clone(&slot)));
        slot.wait(LOBBY_TIMEOUT)
            .map_err(TransportError::Protocol)
    }

    fn find_lobby(&self, lobby_key: &str, timeout: Duration) -> Result<String, TransportError> {
        let slot = Slot::new();
        self.submit(Cmd::FindLobby(lobby_key.to_string(), Arc::clone(&slot)));
        slot.wait(timeout).map_err(|e| {
            if e.contains("未找到") || e.contains("房间") {
                TransportError::NotFound
            } else if e.contains("超时") {
                TransportError::Timeout
            } else {
                TransportError::Protocol(e)
            }
        })
    }

    /// 把一包数据放进出站队列；pump 线程负责真正调用 `EOS_P2P_SendPacket`。
    /// 队列超过 8MB 时阻塞，起背压作用。
    fn send_packet(&self, peer: &str, channel: u8, data: &[u8]) -> io::Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        let guard = self.out_lock.lock().unwrap();
        let mut guard = guard;
        while self.out_bytes.load(Ordering::SeqCst) + data.len() > OUT_QUEUE_MAX {
            guard = self.out_cv.wait(guard).unwrap();
        }
        drop(guard);
        self.out_bytes.fetch_add(data.len(), Ordering::SeqCst);
        self.outgoing.lock().unwrap().push_back(Outgoing {
            peer: peer.to_string(),
            channel,
            data: data.to_vec(),
        });
        self.cmd_cv.notify_all();
        Ok(())
    }

    fn register_tunnel(&self, channel: u8, incoming: Arc<Incoming>) {
        self.channels.lock().unwrap().insert(channel, incoming);
    }

    fn submit(&self, cmd: Cmd) {
        self.cmds.lock().unwrap().push_back(cmd);
        self.cmd_cv.notify_all();
    }

    fn close_lobby(&self) {
        let slot = Slot::new();
        self.submit(Cmd::DestroyLobby(Arc::clone(&slot)));
        let _ = slot.wait(Duration::from_secs(5));
        self.channels.lock().unwrap().clear();
    }

    /// 通知 pump 线程退出，并等待其在本线程完成 EOS 平台释放与 `EOS_Shutdown`。
    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::Release);
        self.cmd_cv.notify_all();
        if let Some(handle) = self.thread.lock().unwrap().take() {
            let _ = handle.join();
        }
    }
}

/// 在 pump 线程内完成 EOS SDK 初始化。
/// 返回后 PUMP 状态已就绪；此后的所有 EOS 调用都留在 pump 线程。
fn init_platform(rt: &EosRuntime) -> Result<(), TransportError> {
    let strings = Box::new(Strings {
        product_name: cstring("enderlink-bridge"),
        product_version: cstring(env!("CARGO_PKG_VERSION")),
        product_id: cstring(&rt.config.product_id),
        sandbox_id: cstring(&rt.config.sandbox_id),
        deployment_id: cstring(&rt.config.deployment_id),
        client_id: cstring(&rt.config.client_id),
        client_secret: cstring(&rt.config.client_secret),
        cache_dir: cstring(
            &crate::lock::data_dir()
                .join("eos-cache")
                .to_string_lossy(),
        ),
        display_name: cstring("Player"),
        bucket: cstring(BUCKET_ID),
        device_model: cstring("enderlink-bridge"),
    });

    let _ = std::fs::create_dir_all(crate::lock::data_dir().join("eos-cache"));

    unsafe {
        let init = sys::EOS_InitializeOptions {
            ApiVersion: sys::EOS_INITIALIZE_API_LATEST as i32,
            ProductName: strings.product_name.as_ptr(),
            ProductVersion: strings.product_version.as_ptr(),
            ..Default::default()
        };
        let r = sys::EOS_Initialize(&init);
        if !ok(r) && r != sys::EOS_EResult_EOS_AlreadyConfigured {
            return Err(TransportError::NotReady(format!(
                "EOS_Initialize 失败：{}",
                result_str(r)
            )));
        }

        let options = sys::EOS_Platform_Options {
            ApiVersion: sys::EOS_PLATFORM_OPTIONS_API_LATEST as i32,
            ProductId: strings.product_id.as_ptr(),
            SandboxId: strings.sandbox_id.as_ptr(),
            DeploymentId: strings.deployment_id.as_ptr(),
            ClientCredentials: sys::EOS_Platform_ClientCredentials {
                ClientId: strings.client_id.as_ptr(),
                ClientSecret: strings.client_secret.as_ptr(),
            },
            bIsServer: sys::EOS_FALSE as _,
            CacheDirectory: strings.cache_dir.as_ptr(),
            Flags: sys::EOS_PF_DISABLE_OVERLAY as u64,
            ..Default::default()
        };
        let platform = sys::EOS_Platform_Create(&options);
        if platform.is_null() {
            return Err(TransportError::NotReady(
                "EOS_Platform_Create 返回空句柄（检查凭据与客户端策略）".into(),
            ));
        }
        let connect = sys::EOS_Platform_GetConnectInterface(platform);
        let p2p = sys::EOS_Platform_GetP2PInterface(platform);
        let lobby = sys::EOS_Platform_GetLobbyInterface(platform);
        if connect.is_null() || p2p.is_null() || lobby.is_null() {
            return Err(TransportError::NotReady(
                "无法获取 EOS Connect / P2P / Lobby 接口".into(),
            ));
        }

        let mut socket = sys::EOS_P2P_SocketId::default();
        socket.ApiVersion = sys::EOS_P2P_SOCKETID_API_LATEST as i32;
        let name = CString::new(SOCKET_NAME).unwrap();
        ptr::copy_nonoverlapping(
            name.as_ptr(),
            socket.SocketName.as_mut_ptr(),
            SOCKET_NAME.len() + 1,
        );

        *PUMP.0.get() = Some(PumpState {
            platform,
            connect,
            p2p,
            lobby,
            socket,
            self_id: ptr::null_mut(),
            self_str: String::new(),
            logged_in: false,
            hosting: false,
            lobby_id: None,
            notify_registered: false,
            strings,
        });
    }

    rt.started.store(true, Ordering::Release);
    Ok(())
}

// ---------------------------------------------------------------------------
// pump 线程
// ---------------------------------------------------------------------------

fn pump_loop(rt: Arc<EosRuntime>) {
    loop {
        if rt.shutdown.load(Ordering::Acquire) {
            break;
        }
        let batch: Vec<Cmd> = {
            let mut q = rt.cmds.lock().unwrap();
            q.drain(..).collect()
        };
        for cmd in batch {
            match cmd {
                Cmd::Login(slot) => {
                    if pump().logged_in {
                        slot.put(Ok(pump().self_str.clone()));
                    } else {
                        start_device_login(slot);
                    }
                }
                Cmd::CreateLobby(announcement, slot) => start_create_lobby(announcement, slot),
                Cmd::DestroyLobby(slot) => start_destroy_lobby(slot),
                Cmd::FindLobby(key, slot) => start_find_lobby(&key, slot),
            }
        }

        unsafe { sys::EOS_Platform_Tick(pump().platform) };
        drain_outgoing(&rt);
        receive_packets(&rt);

        let guard = rt.cmds.lock().unwrap();
        let _ = rt.cmd_cv.wait_timeout(guard, Duration::from_millis(2)).unwrap();
    }

    // EOS SDK 的全部调用都在本线程，清理也必须留在本线程。
    unsafe {
        let platform = pump().platform;
        sys::EOS_Platform_Release(platform);
        sys::EOS_Shutdown();
        *PUMP.0.get() = None;
    }
}

// --- 登录 ------------------------------------------------------------------

fn start_device_login(slot: Arc<Slot<String>>) {
    let st = pump();
    let options = sys::EOS_Connect_CreateDeviceIdOptions {
        ApiVersion: sys::EOS_CONNECT_CREATEDEVICEID_API_LATEST as i32,
        DeviceModel: st.strings.device_model.as_ptr(),
        ..Default::default()
    };
    unsafe {
        sys::EOS_Connect_CreateDeviceId(
            st.connect,
            &options,
            slot_ptr(&slot),
            Some(on_device_id_created),
        )
    };
}

unsafe extern "C" fn on_device_id_created(data: *const sys::EOS_Connect_CreateDeviceIdCallbackInfo) {
    let slot = take_slot::<String>((*data).ClientData);
    let info = &*data;
    if !ok(info.ResultCode) && info.ResultCode != sys::EOS_EResult_EOS_DuplicateNotAllowed {
        slot.put(Err(format!(
            "EOS_Connect_CreateDeviceId：{}",
            result_str(info.ResultCode)
        )));
        return;
    }
    start_connect_login(slot);
}

fn start_connect_login(slot: Arc<Slot<String>>) {
    let st = pump();
    let credentials = sys::EOS_Connect_Credentials {
        ApiVersion: sys::EOS_CONNECT_CREDENTIALS_API_LATEST as i32,
        Token: ptr::null(),
        Type: sys::EOS_EExternalCredentialType_EOS_ECT_DEVICEID_ACCESS_TOKEN,
        ..Default::default()
    };
    // 设备 ID 登录必须提供 UserLoginInfo（DisplayName），否则 SDK 会拒绝。
    let user_info = sys::EOS_Connect_UserLoginInfo {
        ApiVersion: sys::EOS_CONNECT_USERLOGININFO_API_LATEST as i32,
        DisplayName: st.strings.display_name.as_ptr(),
        ..Default::default()
    };
    let options = sys::EOS_Connect_LoginOptions {
        ApiVersion: sys::EOS_CONNECT_LOGIN_API_LATEST as i32,
        Credentials: &credentials,
        UserLoginInfo: &user_info,
        ..Default::default()
    };
    unsafe {
        sys::EOS_Connect_Login(st.connect, &options, slot_ptr(&slot), Some(on_connect_login))
    };
}

unsafe extern "C" fn on_connect_login(data: *const sys::EOS_Connect_LoginCallbackInfo) {
    let slot = take_slot::<String>((*data).ClientData);
    let info = &*data;
    if ok(info.ResultCode) {
        on_logged_in(info.LocalUserId);
        slot.put(Ok(pump().self_str.clone()));
        return;
    }
    if info.ResultCode == sys::EOS_EResult_EOS_InvalidUser && !info.ContinuanceToken.is_null() {
        let st = pump();
        let options = sys::EOS_Connect_CreateUserOptions {
            ApiVersion: sys::EOS_CONNECT_CREATEUSER_API_LATEST as i32,
            ContinuanceToken: info.ContinuanceToken,
            ..Default::default()
        };
        sys::EOS_Connect_CreateUser(st.connect, &options, slot_ptr(&slot), Some(on_user_created));
        return;
    }
    slot.put(Err(format!(
        "EOS_Connect_Login：{}（确认客户端策略为 Peer2Peer、沙盒/部署为 Live）",
        result_str(info.ResultCode)
    )));
}

unsafe extern "C" fn on_user_created(data: *const sys::EOS_Connect_CreateUserCallbackInfo) {
    let slot = take_slot::<String>((*data).ClientData);
    let info = &*data;
    if ok(info.ResultCode) {
        on_logged_in(info.LocalUserId);
        slot.put(Ok(pump().self_str.clone()));
    } else {
        slot.put(Err(format!(
            "EOS_Connect_CreateUser：{}",
            result_str(info.ResultCode)
        )));
    }
}

/// 登录成功后的首次初始化：允许中继、放大队列、接受传入 P2P 连接。
fn on_logged_in(id: sys::EOS_ProductUserId) {
    let first = !pump().logged_in;
    {
        let st = pump();
        st.self_id = id;
        st.self_str = puid_str(id);
        st.logged_in = true;
    }
    if !first {
        return;
    }

    let st = pump();
    unsafe {
        let rc = sys::EOS_P2P_SetRelayControlOptions {
            ApiVersion: sys::EOS_P2P_SETRELAYCONTROL_API_LATEST as i32,
            RelayControl: sys::EOS_ERelayControl_EOS_RC_AllowRelays,
            ..Default::default()
        };
        sys::EOS_P2P_SetRelayControl(st.p2p, &rc);

        let qs = sys::EOS_P2P_SetPacketQueueSizeOptions {
            ApiVersion: sys::EOS_P2P_SETPACKETQUEUESIZE_API_LATEST as i32,
            IncomingPacketQueueMaxSizeBytes: 64u64 << 20,
            OutgoingPacketQueueMaxSizeBytes: 64u64 << 20,
            ..Default::default()
        };
        sys::EOS_P2P_SetPacketQueueSize(st.p2p, &qs);

        let no = sys::EOS_P2P_AddNotifyPeerConnectionRequestOptions {
            ApiVersion: sys::EOS_P2P_ADDNOTIFYPEERCONNECTIONREQUEST_API_LATEST as i32,
            LocalUserId: st.self_id,
            SocketId: &st.socket,
            ..Default::default()
        };
        sys::EOS_P2P_AddNotifyPeerConnectionRequest(
            st.p2p,
            &no,
            ptr::null_mut(),
            Some(on_incoming_connection),
        );
        st.notify_registered = true;
    }
}

unsafe extern "C" fn on_incoming_connection(data: *const sys::EOS_P2P_OnIncomingConnectionRequestInfo) {
    let info = &*data;
    let st = pump();
    if !st.logged_in {
        return;
    }
    let options = sys::EOS_P2P_AcceptConnectionOptions {
        ApiVersion: sys::EOS_P2P_ACCEPTCONNECTION_API_LATEST as i32,
        LocalUserId: st.self_id,
        RemoteUserId: info.RemoteUserId,
        SocketId: &st.socket,
        ..Default::default()
    };
    sys::EOS_P2P_AcceptConnection(st.p2p, &options);
}

// --- 开房 ------------------------------------------------------------------

struct LobbyCtx {
    slot: Arc<Slot<()>>,
    lobby_key: String,
    version: String,
    has_password: bool,
}

fn start_create_lobby(announcement: Announcement, slot: Arc<Slot<()>>) {
    let st = pump();
    if !st.logged_in {
        slot.put(Err("尚未登录 EOS".into()));
        return;
    }
    let options = sys::EOS_Lobby_CreateLobbyOptions {
        ApiVersion: sys::EOS_LOBBY_CREATELOBBY_API_LATEST as i32,
        LocalUserId: st.self_id,
        MaxLobbyMembers: 16,
        PermissionLevel: sys::EOS_ELobbyPermissionLevel_EOS_LPL_PUBLICADVERTISED,
        bPresenceEnabled: sys::EOS_FALSE as _,
        bAllowInvites: sys::EOS_FALSE as _,
        BucketId: st.strings.bucket.as_ptr(),
        bDisableHostMigration: sys::EOS_TRUE as _,
        bEnableRTCRoom: sys::EOS_FALSE as _,
        bEnableJoinById: sys::EOS_FALSE as _,
        ..Default::default()
    };
    let ctx = Box::new(LobbyCtx {
        slot,
        lobby_key: announcement.lobby_key.clone(),
        version: announcement.version.clone(),
        has_password: announcement.has_password,
    });
    unsafe {
        sys::EOS_Lobby_CreateLobby(
            st.lobby,
            &options,
            Box::into_raw(ctx) as *mut c_void,
            Some(on_lobby_created),
        )
    };
}

unsafe extern "C" fn on_lobby_created(data: *const sys::EOS_Lobby_CreateLobbyCallbackInfo) {
    let ctx = Box::from_raw((*data).ClientData as *mut LobbyCtx);
    let info = &*data;
    if !ok(info.ResultCode) {
        ctx.slot.put(Err(format!(
            "EOS_Lobby_CreateLobby：{}",
            result_str(info.ResultCode)
        )));
        return;
    }
    let lobby_id = CStr::from_ptr(info.LobbyId).to_owned();
    {
        let st = pump();
        st.lobby_id = Some(lobby_id.clone());
    }

    let st = pump();
    let mut modification: sys::EOS_HLobbyModification = ptr::null_mut();
    let mo = sys::EOS_Lobby_UpdateLobbyModificationOptions {
        ApiVersion: sys::EOS_LOBBY_UPDATELOBBYMODIFICATION_API_LATEST as i32,
        LocalUserId: st.self_id,
        LobbyId: lobby_id.as_ptr(),
        ..Default::default()
    };
    let r = sys::EOS_Lobby_UpdateLobbyModification(st.lobby, &mo, &mut modification);
    if !ok(r) || modification.is_null() {
        ctx.slot.put(Err(format!(
            "EOS_Lobby_UpdateLobbyModification：{}",
            result_str(r)
        )));
        return;
    }

    // Lobby 上只放房间号哈希、版本号、是否需要密码；明文房间号与密码绝不进属性。
    let attrs: Vec<(CString, CString)> = vec![
        (cstring("mch"), cstring(&ctx.lobby_key)),
        (cstring("ver"), cstring(&ctx.version)),
        (cstring("pw"), cstring(if ctx.has_password { "1" } else { "0" })),
    ];
    for (key, value) in &attrs {
        let mut attribute = sys::EOS_Lobby_AttributeData::default();
        attribute.ApiVersion = sys::EOS_LOBBY_ATTRIBUTEDATA_API_LATEST as i32;
        attribute.Key = key.as_ptr();
        attribute.Value.AsUtf8 = value.as_ptr();
        attribute.ValueType = sys::EOS_EAttributeType_EOS_AT_STRING;
        let ao = sys::EOS_LobbyModification_AddAttributeOptions {
            ApiVersion: sys::EOS_LOBBYMODIFICATION_ADDATTRIBUTE_API_LATEST as i32,
            Attribute: &attribute,
            Visibility: sys::EOS_ELobbyAttributeVisibility_EOS_LAT_PUBLIC,
            ..Default::default()
        };
        sys::EOS_LobbyModification_AddAttribute(modification, &ao);
    }

    let uo = sys::EOS_Lobby_UpdateLobbyOptions {
        ApiVersion: sys::EOS_LOBBY_UPDATELOBBY_API_LATEST as i32,
        LobbyModificationHandle: modification,
        ..Default::default()
    };
    sys::EOS_Lobby_UpdateLobby(
        st.lobby,
        &uo,
        Box::into_raw(ctx) as *mut c_void,
        Some(on_lobby_updated),
    );
    sys::EOS_LobbyModification_Release(modification);
}

unsafe extern "C" fn on_lobby_updated(data: *const sys::EOS_Lobby_UpdateLobbyCallbackInfo) {
    let ctx = Box::from_raw((*data).ClientData as *mut LobbyCtx);
    let info = &*data;
    if ok(info.ResultCode) {
        pump().hosting = true;
        ctx.slot.put(Ok(()));
    } else {
        ctx.slot.put(Err(format!(
            "EOS_Lobby_UpdateLobby：{}",
            result_str(info.ResultCode)
        )));
    }
}

fn start_destroy_lobby(slot: Arc<Slot<()>>) {
    let st = pump();
    let Some(lobby_id) = st.lobby_id.take() else {
        st.hosting = false;
        slot.put(Ok(()));
        return;
    };
    st.hosting = false;
    let options = sys::EOS_Lobby_DestroyLobbyOptions {
        ApiVersion: sys::EOS_LOBBY_DESTROYLOBBY_API_LATEST as i32,
        LocalUserId: st.self_id,
        LobbyId: lobby_id.as_ptr(),
        ..Default::default()
    };
    unsafe {
        sys::EOS_Lobby_DestroyLobby(
            st.lobby,
            &options,
            slot_ptr(&slot),
            Some(on_lobby_destroyed),
        )
    };
}

unsafe extern "C" fn on_lobby_destroyed(data: *const sys::EOS_Lobby_DestroyLobbyCallbackInfo) {
    let slot = take_slot::<()>((*data).ClientData);
    let _ = &*data;
    slot.put(Ok(()));
}

// --- 加入 ------------------------------------------------------------------

struct SearchCtx {
    slot: Arc<Slot<String>>,
    search: sys::EOS_HLobbySearch,
}

fn start_find_lobby(lobby_key: &str, slot: Arc<Slot<String>>) {
    let st = pump();
    if !st.logged_in {
        slot.put(Err("尚未登录 EOS".into()));
        return;
    }
    unsafe {
        let co = sys::EOS_Lobby_CreateLobbySearchOptions {
            ApiVersion: sys::EOS_LOBBY_CREATELOBBYSEARCH_API_LATEST as i32,
            MaxResults: 1,
            ..Default::default()
        };
        let mut search: sys::EOS_HLobbySearch = ptr::null_mut();
        let r = sys::EOS_Lobby_CreateLobbySearch(st.lobby, &co, &mut search);
        if !ok(r) || search.is_null() {
            slot.put(Err(format!(
                "EOS_Lobby_CreateLobbySearch：{}",
                result_str(r)
            )));
            return;
        }

        let key = cstring("mch");
        let value = cstring(lobby_key);
        let mut attribute = sys::EOS_Lobby_AttributeData::default();
        attribute.ApiVersion = sys::EOS_LOBBY_ATTRIBUTEDATA_API_LATEST as i32;
        attribute.Key = key.as_ptr();
        attribute.Value.AsUtf8 = value.as_ptr();
        attribute.ValueType = sys::EOS_EAttributeType_EOS_AT_STRING;
        let po = sys::EOS_LobbySearch_SetParameterOptions {
            ApiVersion: sys::EOS_LOBBYSEARCH_SETPARAMETER_API_LATEST as i32,
            Parameter: &attribute,
            ComparisonOp: sys::EOS_EComparisonOp_EOS_CO_EQUAL,
            ..Default::default()
        };
        sys::EOS_LobbySearch_SetParameter(search, &po);

        let fo = sys::EOS_LobbySearch_FindOptions {
            ApiVersion: sys::EOS_LOBBYSEARCH_FIND_API_LATEST as i32,
            LocalUserId: st.self_id,
            ..Default::default()
        };
        let ctx = Box::new(SearchCtx {
            slot: Arc::clone(&slot),
            search,
        });
        sys::EOS_LobbySearch_Find(
            search,
            &fo,
            Box::into_raw(ctx) as *mut c_void,
            Some(on_search_done),
        );
    }
}

unsafe extern "C" fn on_search_done(data: *const sys::EOS_LobbySearch_FindCallbackInfo) {
    let ctx = Box::from_raw((*data).ClientData as *mut SearchCtx);
    let info = &*data;
    let mut result = Err("未找到房间".to_string());
    if ok(info.ResultCode) {
        let co = sys::EOS_LobbySearch_GetSearchResultCountOptions {
            ApiVersion: sys::EOS_LOBBYSEARCH_GETSEARCHRESULTCOUNT_API_LATEST as i32,
            ..Default::default()
        };
        if sys::EOS_LobbySearch_GetSearchResultCount(ctx.search, &co) > 0 {
            let ro = sys::EOS_LobbySearch_CopySearchResultByIndexOptions {
                ApiVersion: sys::EOS_LOBBYSEARCH_COPYSEARCHRESULTBYINDEX_API_LATEST as i32,
                LobbyIndex: 0,
                ..Default::default()
            };
            let mut details: sys::EOS_HLobbyDetails = ptr::null_mut();
            let r = sys::EOS_LobbySearch_CopySearchResultByIndex(ctx.search, &ro, &mut details);
            if ok(r) && !details.is_null() {
                let oo = sys::EOS_LobbyDetails_GetLobbyOwnerOptions {
                    ApiVersion: sys::EOS_LOBBYDETAILS_GETLOBBYOWNER_API_LATEST as i32,
                    ..Default::default()
                };
                let owner = sys::EOS_LobbyDetails_GetLobbyOwner(details, &oo);
                let owner_str = puid_str(owner);
                if !owner_str.is_empty() && owner_str != pump().self_str {
                    result = Ok(owner_str);
                }
                sys::EOS_LobbyDetails_Release(details);
            }
        }
    }
    sys::EOS_LobbySearch_Release(ctx.search);
    ctx.slot.put(result);
}

// --- P2P 收发 ---------------------------------------------------------------

fn drain_outgoing(rt: &EosRuntime) {
    let batch: Vec<Outgoing> = rt.outgoing.lock().unwrap().drain(..).collect();
    if batch.is_empty() {
        return;
    }
    let st = pump();
    for outgoing in batch {
        rt.out_bytes
            .fetch_sub(outgoing.data.len(), Ordering::SeqCst);
        rt.out_cv.notify_all();

        let peer_c = cstring(&outgoing.peer);
        let remote = unsafe { sys::EOS_ProductUserId_FromString(peer_c.as_ptr()) };
        if remote.is_null() {
            continue;
        }
        for chunk in outgoing.data.chunks(MAX_PACKET) {
            let options = sys::EOS_P2P_SendPacketOptions {
                ApiVersion: sys::EOS_P2P_SENDPACKET_API_LATEST as i32,
                LocalUserId: st.self_id,
                RemoteUserId: remote,
                SocketId: &st.socket,
                Channel: outgoing.channel,
                DataLengthBytes: chunk.len() as u32,
                Data: chunk.as_ptr() as *const c_void,
                bAllowDelayedDelivery: sys::EOS_TRUE as _,
                Reliability: sys::EOS_EPacketReliability_EOS_PR_ReliableOrdered,
                bDisableAutoAcceptConnection: sys::EOS_FALSE as _,
                ..Default::default()
            };
            unsafe { sys::EOS_P2P_SendPacket(st.p2p, &options) };
        }
    }
}

fn receive_packets(rt: &EosRuntime) {
    let st = pump();
    if !st.logged_in {
        return;
    }
    for _ in 0..1024 {
        let so = sys::EOS_P2P_GetNextReceivedPacketSizeOptions {
            ApiVersion: sys::EOS_P2P_GETNEXTRECEIVEDPACKETSIZE_API_LATEST as i32,
            LocalUserId: st.self_id,
            RequestedChannel: ptr::null(),
            ..Default::default()
        };
        let mut size: u32 = 0;
        let r = unsafe { sys::EOS_P2P_GetNextReceivedPacketSize(st.p2p, &so, &mut size) };
        if !ok(r) || size == 0 {
            break;
        }
        let mut buf = vec![0u8; size as usize];
        let mut from: sys::EOS_ProductUserId = ptr::null_mut();
        let mut socket = sys::EOS_P2P_SocketId::default();
        let mut channel: u8 = 0;
        let mut written: u32 = 0;
        let ro = sys::EOS_P2P_ReceivePacketOptions {
            ApiVersion: sys::EOS_P2P_RECEIVEPACKET_API_LATEST as i32,
            LocalUserId: st.self_id,
            MaxDataSizeBytes: size,
            RequestedChannel: ptr::null(),
            ..Default::default()
        };
        let r = unsafe {
            sys::EOS_P2P_ReceivePacket(
                st.p2p,
                &ro,
                &mut from,
                &mut socket,
                &mut channel,
                buf.as_mut_ptr() as *mut c_void,
                &mut written,
            )
        };
        if !ok(r) || written == 0 {
            break;
        }
        buf.truncate(written as usize);
        let peer = puid_str(from);

        let channels = rt.channels.lock().unwrap();
        if let Some(incoming) = channels.get(&channel) {
            incoming.push(&buf);
            continue;
        }
        drop(channels);
        if st.hosting {
            // 同一 (peer, channel) 的首批数据先攒在 pending 里，accept() 时一并交给隧道。
            let mut pending = rt.pending.lock().unwrap();
            if let Some(entry) = pending
                .iter_mut()
                .find(|p| p.peer == peer && p.channel == channel)
            {
                entry.data.extend_from_slice(&buf);
            } else {
                pending.push_back(Pending {
                    peer,
                    channel,
                    data: buf,
                });
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Transport / HostHandle / Duplex 适配（上层零改动）
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Incoming {
    state: Mutex<(VecDeque<u8>, bool)>,
    ready: Condvar,
}

impl Incoming {
    fn with_data(data: &[u8]) -> Incoming {
        let mut queue = VecDeque::new();
        queue.extend(data.iter().copied());
        Incoming {
            state: Mutex::new((queue, false)),
            ready: Condvar::new(),
        }
    }

    fn push(&self, data: &[u8]) {
        let mut guard = self.state.lock().unwrap();
        guard.0.extend(data.iter().copied());
        self.ready.notify_all();
    }

    fn close(&self) {
        let mut guard = self.state.lock().unwrap();
        guard.1 = true;
        self.ready.notify_all();
    }
}

/// EOS 后端。
pub struct EosTransport {
    runtime: Arc<EosRuntime>,
}

impl EosTransport {
    pub fn new(config: EosConfig) -> EosTransport {
        EosTransport {
            runtime: EosRuntime::instance(&config),
        }
    }

    pub fn config(&self) -> &EosConfig {
        self.runtime.config()
    }
}

impl Transport for EosTransport {
    fn name(&self) -> &'static str {
        "eos"
    }

    fn host(&self, announcement: &Announcement) -> Result<Box<dyn HostHandle>, TransportError> {
        self.runtime.initialize()?;
        self.runtime.anonymous_login()?;
        self.runtime.create_lobby(announcement)?;
        Ok(Box::new(EosHost {
            runtime: Arc::clone(&self.runtime),
            room_code: announcement.room_code.clone(),
        }))
    }

    fn join(
        &self,
        lobby_key: &str,
        timeout: Duration,
    ) -> Result<(PeerInfo, BoxedDuplex), TransportError> {
        self.runtime.initialize()?;
        let device_id = self.runtime.anonymous_login()?;
        let host = self.runtime.find_lobby(lobby_key, timeout)?;

        let incoming = Arc::new(Incoming::default());
        self.runtime.register_tunnel(1, Arc::clone(&incoming));
        let tunnel = EosTunnel {
            channel: 1,
            incoming,
            runtime: Arc::clone(&self.runtime),
            peer: host,
        };
        Ok((PeerInfo { device_id }, Box::new(tunnel)))
    }
}

/// 一条 EOS P2P 隧道，对外仍是 `Read + Write`。
pub struct EosTunnel {
    channel: u8,
    incoming: Arc<Incoming>,
    runtime: Arc<EosRuntime>,
    peer: String,
}

impl Read for EosTunnel {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let (lock, cv) = (&self.incoming.state, &self.incoming.ready);
        let mut guard = lock.lock().unwrap();
        loop {
            if !guard.0.is_empty() {
                let n = buf.len().min(guard.0.len());
                for slot in buf[..n].iter_mut() {
                    *slot = guard.0.pop_front().unwrap();
                }
                return Ok(n);
            }
            if guard.1 {
                return Ok(0);
            }
            guard = cv.wait(guard).unwrap();
        }
    }
}

impl Write for EosTunnel {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // EOS 单包上限 1170 字节；大块在这里切分，pump 线程依次发送。
        for chunk in buf.chunks(MAX_PACKET) {
            self.runtime.send_packet(&self.peer, self.channel, chunk)?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Duplex for EosTunnel {
    fn clone_duplex(&self) -> io::Result<BoxedDuplex> {
        Ok(Box::new(EosTunnel {
            channel: self.channel,
            incoming: Arc::clone(&self.incoming),
            runtime: Arc::clone(&self.runtime),
            peer: self.peer.clone(),
        }))
    }

    fn shutdown(&self) -> io::Result<()> {
        self.incoming.close();
        self.runtime.channels.lock().unwrap().remove(&self.channel);
        Ok(())
    }
}

/// 房主侧句柄：从 pump 线程攒下的 pending 队列里取新隧道。
struct EosHost {
    runtime: Arc<EosRuntime>,
    #[allow(dead_code)]
    room_code: String,
}

impl HostHandle for EosHost {
    fn accept(&mut self) -> Result<Option<(PeerInfo, BoxedDuplex)>, TransportError> {
        let pending = self.runtime.pending.lock().unwrap().pop_front();
        let Some(entry) = pending else {
            return Ok(None);
        };
        let incoming = Arc::new(Incoming::with_data(&entry.data));
        self.runtime
            .register_tunnel(entry.channel, Arc::clone(&incoming));
        let tunnel = EosTunnel {
            channel: entry.channel,
            incoming,
            runtime: Arc::clone(&self.runtime),
            peer: entry.peer.clone(),
        };
        Ok(Some((
            PeerInfo {
                device_id: entry.peer,
            },
            Box::new(tunnel),
        )))
    }

    fn close(&mut self) {
        self.runtime.close_lobby();
    }
}

/// 供 `--eos-selftest` 使用：只做初始化 + 匿名登录，返回 ProductUserId。
pub fn selftest(config: &EosConfig) -> Result<String, TransportError> {
    let runtime = EosRuntime::instance(config);
    runtime.initialize()?;
    runtime.anonymous_login()
}

/// 返回实际加载的 EOS SDK 版本字符串（用于自检输出）。
pub fn sdk_version() -> String {
    unsafe {
        let p = EOS_GetVersion();
        if p.is_null() {
            return "unknown".to_string();
        }
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

/// 关闭 EOS Runtime（命令行工具退出前调用，避免 SDK 后台线程在进程退出时崩溃）。
pub fn shutdown_runtime(config: &EosConfig) {
    EosRuntime::instance(config).shutdown();
}
