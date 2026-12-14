//! 极简本地 HTTP 资产服务：把插件 UI 里超大的内联脚本（20MB 级）改为 HTTP 外链加载。
//!
//! 实测（麒麟 WebKitGTK 2.38）：内联 20MB module 不执行、blob 20MB 不可靠，
//! 而 HTTP 提供的 20MB module 正常执行。仅监听 127.0.0.1 的随机端口，随进程退出。

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, OnceLock};

static ASSETS: OnceLock<Arc<Mutex<HashMap<String, Vec<u8>>>>> = OnceLock::new();

fn assets() -> Arc<Mutex<HashMap<String, Vec<u8>>>> {
    ASSETS.get_or_init(|| Arc::new(Mutex::new(HashMap::new()))).clone()
}

/// 启动服务并返回端口。失败返回 0（调用方降级为 blob）。
pub fn start() -> u16 {
    let listener = match TcpListener::bind(("127.0.0.1", 0)) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("[dbx-shell] 资产服务启动失败: {error}");
            return 0;
        }
    };
    let port = listener.local_addr().map(|addr| addr.port()).unwrap_or(0);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    std::thread::spawn(move || handle(stream));
                }
                Err(_) => continue,
            }
        }
    });
    port
}

pub fn register(id: &str, code: String) {
    if let Ok(mut map) = assets().lock() {
        map.insert(id.to_string(), code.into_bytes());
    }
}

fn handle(mut stream: TcpStream) {
    let mut buffer = [0u8; 8192];
    let Ok(read) = stream.read(&mut buffer) else { return };
    let request = String::from_utf8_lossy(&buffer[..read]);
    let path = request.lines().next().and_then(|line| line.split_whitespace().nth(1)).unwrap_or("/");
    let id = path.trim_start_matches("/a/").trim_end_matches(".js");
    let body = assets().lock().ok().and_then(|map| map.get(id).cloned());
    let (status, content_type, payload) = match body {
        Some(bytes) => ("200 OK", "text/javascript; charset=utf-8", bytes),
        None => ("404 Not Found", "text/plain; charset=utf-8", b"not found".to_vec()),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&payload);
    let _ = stream.flush();
}
