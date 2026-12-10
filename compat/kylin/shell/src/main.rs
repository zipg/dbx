//! dbx 桌面外壳：把静态 musl `dbx-web` 运行时装进 GTK3 + WebKitGTK 4.0 窗口。
//!
//! 目标环境是 glibc 2.31 / WebKitGTK 4.0 的国产信创桌面（银河麒麟 V10 SP1、
//! 统信 UOS 20）。Tauri 2 在这类系统上不可用（绑定 webkit2gtk-4.1 + soup3），
//! 所以桌面壳与后端运行时在这里被拆开：后端是零 glibc 依赖的静态二进制，
//! 外壳只链接系统自带的 GTK3 / WebKitGTK 4.0。

mod backend;
mod render;
// 见 compat_shim.rs：去掉 glibc 2.29 唯一符号依赖
mod compat_shim;
mod ui;

use std::path::PathBuf;

fn main() {
    let code = real_main();
    std::process::exit(code);
}

fn print_help() {
    println!(
        "DBX 桌面外壳（麒麟 V10 / UOS 兼容版）\n\
         \n\
         用法: dbx-desktop [选项]\n\
         \n\
         选项:\n\
           --smoke-test            仅启动后端、登录并校验会话后退出（CI 用）\n\
           --ui-smoke <目录>        真渲染探针，报告写入 <目录>/ui-smoke-report.json
           --hold <秒>             探针完成后保持窗口存活，便于外部抓屏
           --disable-gpu           软件渲染兜底（关 DMABUF/合成器/强制 llvmpipe），白屏时用
           --safe-mode             同 --disable-gpu\n\
           --verbose, -v           把后端日志透传到 stderr\n\
           --version, -V           打印版本\n\
           --help, -h              打印本帮助\n\
         \n\
         环境变量:\n\
           DBX_WEB_BIN             覆盖 libexec/dbx-web-bin 路径\n\
           DBX_STATIC_DIR          覆盖前端产物目录\n\
           DBX_DATA_DIR            覆盖数据目录（默认 $XDG_DATA_HOME/com.dbx.desktop/data）\n\
           DBX_PORT                指定后端端口（默认桌面专用段 47100..47199，并记住上次端口）
                                   —— 刻意避开 dbx-web 默认的 4224，避免与已有 web 部署抢端口\n\
           DBX_SHELL_VERBOSE=1     等于 --verbose
           DBX_SHELL_SAFE_RENDER=1 等于 --disable-gpu"
    );
}

fn real_main() -> i32 {
    let mut smoke_backend = false;
    let mut smoke_ui: Option<PathBuf> = None;
    let mut hold_seconds: u32 = 0;
    let mut force_safe_render = false;
    let mut verbose = std::env::var_os("DBX_SHELL_VERBOSE").is_some();

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--smoke-test" => smoke_backend = true,
            "--ui-smoke" => {
                smoke_ui = Some(PathBuf::from(args.next().unwrap_or_else(|| "ui-smoke".to_string())));
                smoke_backend = false;
            }
            "--disable-gpu" | "--safe-mode" => force_safe_render = true,
            "--hold" => {
                hold_seconds = args.next().and_then(|value| value.parse().ok()).unwrap_or(0);
            }
            "--verbose" | "-v" => verbose = true,
            "--help" | "-h" => {
                print_help();
                return 0;
            }
            "--version" | "-V" => {
                println!("dbx-desktop (kylin shell) {} build {}", env!("CARGO_PKG_VERSION"), render::BUILD_TAG);
                return 0;
            }
            other => {
                // `dbx://` 深链与命令行传入的 .sql 文件当前不参与启动流程，
                // 保持安静以免污染桌面启动器日志。
                eprintln!("[dbx-shell] 忽略参数: {other}");
            }
        }
    }

    let paths = match backend::resolve_paths() {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("[dbx-shell] {error}");
            return 1;
        }
    };

    // 渲染兜底必须在创建 WebView 之前确定（WebKit 只读一次这些变量）。
    render::record_environment(&paths.data_dir);
    let marker_present = render::safe_render_marker_present(&paths.data_dir);
    if force_safe_render || marker_present || render::safe_render_requested_by_env() {
        let reason = if force_safe_render {
            "命令行 --disable-gpu/--safe-mode"
        } else if marker_present {
            "上次启动检测到白屏，沿用软件渲染"
        } else {
            "DBX_SHELL_SAFE_RENDER=1"
        };
        render::apply_safe_render(&paths.data_dir, reason);
    }

    let started = std::time::Instant::now();
    let mut backend = match backend::Backend::start(&paths, verbose) {
        Ok(backend) => backend,
        Err(error) => {
            eprintln!("[dbx-shell] {error}");
            return 1;
        }
    };
    let startup_ms = started.elapsed().as_millis();

    if smoke_backend {
        let report = serde_json::json!({
            "ok": true,
            "port": backend.port,
            "startupMs": startup_ms,
            "dataDir": paths.data_dir.to_string_lossy(),
            "backendBin": paths.backend_bin.to_string_lossy(),
            "staticDir": paths.static_dir.as_ref().map(|dir| dir.to_string_lossy().to_string()),
            "sessionCookie": backend.session_cookie.is_some(),
            "shellVersion": env!("CARGO_PKG_VERSION"),
        });
        println!("{report:#}");
        backend.shutdown();
        return 0;
    }

    render::log(
        &paths.data_dir,
        &format!("后端就绪 port={} 用时={}ms 数据目录={}", backend.port, startup_ms, paths.data_dir.display()),
    );
    eprintln!(
        "[dbx-shell] 后端就绪 http://127.0.0.1:{}（{} ms），数据目录 {}",
        backend.port,
        startup_ms,
        paths.data_dir.display()
    );

    ui::run(paths.icon.clone(), backend, smoke_ui, hold_seconds, paths.data_dir.clone())
}
