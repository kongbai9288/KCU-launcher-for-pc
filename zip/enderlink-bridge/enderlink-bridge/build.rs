use std::env;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    println!("cargo:rustc-env=BRIDGE_COMPILE_TIMESTAMP={secs}");
    println!("cargo:rerun-if-changed=build.rs");

    // --features eos 时才需要链接 EOS SDK 动态库。
    // SDK 本体不进工程、不进交付包：用户从 Epic 后台下载后，用
    //   EOS_SDK_DIR=/path/to/SDK cargo build --release --features eos
    // 指定路径即可；cargo check 不做链接，无需 SDK 也能过。
    if env::var_os("CARGO_FEATURE_EOS").is_some() {
        configure_eos_link();
    }
    println!("cargo:rerun-if-env-changed=EOS_SDK_DIR");
    println!("cargo:rerun-if-env-changed=EOS_LIB_DIR");
}

fn configure_eos_link() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let mut search_dirs: Vec<PathBuf> = Vec::new();

    // EOS_LIB_DIR 优先级最高：直接指向含动态库/导入库的目录。
    if let Some(dir) = env::var_os("EOS_LIB_DIR") {
        search_dirs.push(PathBuf::from(dir));
    }
    if let Some(dir) = env::var_os("EOS_SDK_DIR") {
        let root = PathBuf::from(dir);
        search_dirs.push(root.join("Bin"));
        search_dirs.push(root.join("Lib"));
    }
    for dir in &search_dirs {
        println!("cargo:rustc-link-search=native={}", dir.display());
    }

    let lib = match target_os.as_str() {
        "windows" => "EOSSDK-Win64-Shipping",
        "macos" => "EOSSDK-Mac-Shipping",
        _ => "EOSSDK-Linux-Shipping",
    };
    println!("cargo:rustc-link-lib=dylib={lib}");

    // 运行时从可执行文件所在目录加载 SDK 动态库，免设 LD_LIBRARY_PATH / PATH。
    match target_os.as_str() {
        "linux" => println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN"),
        "macos" => println!("cargo:rustc-link-arg=-Wl,-rpath,@loader_path"),
        _ => {}
    }

    if search_dirs.is_empty() {
        println!(
            "cargo:warning=eos feature 已启用但未设置 EOS_SDK_DIR/EOS_LIB_DIR；链接时需要本机 EOS SDK 动态库。"
        );
    }
}
