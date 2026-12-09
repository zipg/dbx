//! GTK3 + WebKitGTK 4.0 窗口层。
//!
//! 只做四件事：预置会话 cookie、加载回环地址、把外链交给系统浏览器、把下载
//! 交给 GTK 文件对话框。`--ui-smoke` 的真渲染探针结果通过 `document.title`
//! 回传（避免依赖 javascriptcore 绑定），截图由 CI 侧的 X11 抓屏完成。

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use gio::prelude::*;
use glib::Cast;
use gtk::prelude::*;
use webkit2gtk::prelude::*;

use crate::backend::Backend;

/// 探针（ES5，兼容 JSC 2.38）：把结果写进 document.title 供外壳读取。
const PROBE_JS: &str = r#"(function () {
  try {
    var state = window.__dbxSmoke || { errors: [], rejections: [] };
    var root = document.getElementById('app') || document.body || document.documentElement;
    document.title = JSON.stringify({
      url: String(location.href),
      readyState: String(document.readyState || ''),
      elements: document.getElementsByTagName('*').length,
      appChildren: root ? root.getElementsByTagName('*').length : 0,
      passwordInputs: document.querySelectorAll('input[type=password]').length,
      errors: (state.errors || []).slice(0, 5),
      rejections: (state.rejections || []).slice(0, 5)
    });
  } catch (error) {
    document.title = JSON.stringify({ fatal: String(error) });
  }
})();"#;

/// 轻量错误收集器，随页面加载完成后注入（catch 首屏之后的运行时错误）。
const ERROR_COLLECTOR_JS: &str = r#"(function () {
  if (window.__dbxSmoke) { return; }
  window.__dbxSmoke = { errors: [], rejections: [] };
  window.addEventListener('error', function (event) {
    try {
      var target = event && event.target;
      var detail = (event && event.message) || (target && target.tagName) || (event && event.type) || 'error';
      window.__dbxSmoke.errors.push(String(detail));
    } catch (ignored) {}
  }, true);
  window.addEventListener('unhandledrejection', function (event) {
    try { window.__dbxSmoke.rejections.push(String(event.reason)); } catch (ignored) {}
  });
})();"#;

#[derive(Clone)]
struct LaunchInfo {
    port: u16,
    cookie: Option<(String, String)>,
    icon: Option<PathBuf>,
}

pub fn run(icon: Option<PathBuf>, backend: Backend, smoke_out: Option<PathBuf>, hold_seconds: u32) -> i32 {
    let launch = LaunchInfo { port: backend.port, cookie: backend.cookie_parts(), icon };

    let app = gtk::Application::new(Some("com.dbx.desktop"), gio::ApplicationFlags::empty());
    let backend_state = Rc::new(RefCell::new(Some(backend)));
    let smoke_state = Rc::new(RefCell::new(smoke_out));
    let launch_state = Rc::new(launch);
    let smoke_result: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));

    app.connect_activate(glib::clone!(@strong smoke_state, @strong launch_state, @strong smoke_result => move |app| {
        if let Some(window) = app.windows().first() {
            window.present();
            return;
        }
        let launch = launch_state.clone();
        let smoke = smoke_state.borrow_mut().take();
        let (window, webview) = build_window(app, &launch);
        window.show_all();

        if let Some(out_dir) = smoke {
            attach_ui_smoke(&webview, &out_dir, hold_seconds, smoke_result.clone());
        }

        webview.load_uri(&format!("http://127.0.0.1:{}/", launch.port));
    }));

    let state_for_shutdown = backend_state.clone();
    app.connect_shutdown(move |_| {
        if let Ok(mut guard) = state_for_shutdown.try_borrow_mut() {
            if let Some(mut backend) = guard.take() {
                backend.shutdown();
            }
        }
    });

    let exit_code = app.run();
    if let Ok(mut guard) = backend_state.try_borrow_mut() {
        if let Some(mut backend) = guard.take() {
            backend.shutdown();
        }
    }
    match *smoke_result.borrow() {
        Some(ok) => {
            if ok {
                0
            } else {
                1
            }
        }
        None => exit_code,
    }
}

fn build_window(app: &gtk::Application, launch: &LaunchInfo) -> (gtk::ApplicationWindow, webkit2gtk::WebView) {
    let context = webkit2gtk::WebContext::default();

    if let Some((name, value)) = &launch.cookie {
        if let Some(cookie_manager) = context.cookie_manager() {
            let mut cookie = soup2::Cookie::new(name.as_str(), value.as_str(), "127.0.0.1", "/", -1);
            cookie.set_http_only(true);
            cookie.set_secure(false);
            cookie_manager.add_cookie(&mut cookie, None::<&gio::Cancellable>, |result| {
                if let Err(error) = result {
                    eprintln!("[dbx-shell] 会话 cookie 写入失败: {error}");
                }
            });
        }
    }

    let webview = webkit2gtk::WebView::with_context(&context);
    if let Some(settings) = webview.settings() {
        settings.set_enable_webgl(true);
        settings.set_enable_smooth_scrolling(true);
        settings.set_enable_page_cache(false);
    }

    let origin = format!("http://127.0.0.1:{}", launch.port);
    webview.connect_decide_policy(glib::clone!(@strong origin => move |_, decision, decision_type| {
        if decision_type != webkit2gtk::PolicyDecisionType::NavigationAction {
            return false;
        }
        let Some(action) = decision.downcast_ref::<webkit2gtk::NavigationAction>() else {
            return false;
        };
        if action.navigation_type() != webkit2gtk::NavigationType::LinkClicked {
            return false;
        }
        let Some(uri) = action.request().and_then(|request| request.uri()) else {
            return false;
        };
        if uri.starts_with(&origin) {
            return false;
        }
        if let Err(error) = gtk::show_uri_on_window(None::<&gtk::Window>, &uri, gtk::current_event_time()) {
            eprintln!("[dbx-shell] 无法用系统浏览器打开 {uri}: {error}");
        }
        decision.ignore();
        true
    }));

    context.connect_download_started(|_, download| {
        download.connect_decide_destination(|download, suggested| {
            let dialog = gtk::FileChooserNative::new(
                Some("保存文件 - DBX"),
                None::<&gtk::Window>,
                gtk::FileChooserAction::Save,
                Some("保存"),
                Some("取消"),
            );
            dialog.set_current_name(suggested);
            dialog.set_do_overwrite_confirmation(true);
            let accepted = dialog.run() == gtk::ResponseType::Accept;
            let chosen = dialog.filename();
            dialog.hide();
            match (accepted, chosen) {
                (true, Some(path)) => {
                    download.set_destination(&format!("file://{}", path.to_string_lossy()));
                    true
                }
                _ => {
                    download.cancel();
                    false
                }
            }
        });
    });

    let window = gtk::ApplicationWindow::new(app);
    window.set_title("DBX");
    window.set_default_size(1400, 880);
    window.set_size_request(960, 620);
    if let Some(icon) = &launch.icon {
        if let Err(error) = window.set_icon_from_file(icon) {
            eprintln!("[dbx-shell] 图标加载失败 {}: {error}", icon.display());
        }
    }
    window.add(&webview);

    (window, webview)
}

fn attach_ui_smoke(
    webview: &webkit2gtk::WebView,
    out_dir: &Path,
    hold_seconds: u32,
    smoke_result: Rc<RefCell<Option<bool>>>,
) {
    let out_dir: PathBuf = out_dir.to_path_buf();

    webview.connect_load_changed(glib::clone!(@strong out_dir, @strong smoke_result => move |webview, event| {
        if event != webkit2gtk::LoadEvent::Finished {
            return;
        }
        let webview = webview.clone();
        let out_dir = out_dir.clone();
        let started = Instant::now();

        // 首屏挂载与首轮接口请求需要时间；8s 后注入收集器并打点。
        glib::timeout_add_seconds_local_once(8, move || {
            let webview_for_probe = webview.clone();
            webview.run_javascript(ERROR_COLLECTOR_JS, None::<&gio::Cancellable>, |_| {});
            webview.run_javascript(PROBE_JS, None::<&gio::Cancellable>, |_| {});

            let webview_for_title = webview_for_probe.clone();
            let out_dir = out_dir.clone();
            // 给 JSC 一点时间把 title 写回。
            glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                let raw_title = webview_for_title.title().map(|title| title.to_string()).unwrap_or_default();
                let probe = serde_json::from_str::<serde_json::Value>(&raw_title)
                    .unwrap_or_else(|_| serde_json::json!({ "fatal": format!("探针结果无法解析: {raw_title}") }));

                *smoke_result.borrow_mut() = Some(false);
                let probe_ok = probe.get("fatal").is_none()
                    && probe.get("errors").and_then(|value| value.as_array()).map(|items| items.is_empty()).unwrap_or(false)
                    && probe.get("elements").and_then(|value| value.as_u64()).unwrap_or(0) >= 10
                    && probe.get("passwordInputs").and_then(|value| value.as_u64()).unwrap_or(1) == 0;

                let report = serde_json::json!({
                    "ok": probe_ok,
                    "launchToProbeMs": started.elapsed().as_millis(),
                    "probe": probe,
                    "holdSeconds": hold_seconds,
                });
                let report_path = out_dir.join("ui-smoke-report.json");
                if let Some(parent) = report_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&report_path, format!("{report:#}\n"));
                println!("{report:#}");

                *smoke_result.borrow_mut() = Some(probe_ok);
                if probe_ok {
                    println!("UI_SMOKE_PASS");
                } else {
                    eprintln!("UI_SMOKE_FAIL: {}", report_path.display());
                }

                if hold_seconds > 0 {
                    // 给外部抓屏（Xvfb + xwd/import）留出窗口存活时间。
                    glib::timeout_add_seconds_local_once(hold_seconds, || {
                        gtk::main_quit();
                    });
                } else {
                    gtk::main_quit();
                }
            });
        });
    }));
}
