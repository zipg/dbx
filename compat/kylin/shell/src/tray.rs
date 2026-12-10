//! 系统托盘（StatusNotifierItem / dbusmenu）。
//!
//! 只用纯 Rust 的 `ksni`（底层走 `dbus`），不依赖 GTK 的 libappindicator —— 麒麟/UOS
//! 上只有旧版 `libappindicator3` 且不一定带开发头文件，走 SNI 更稳。
//! UKUI/Deepin 面板都实现了 `org.kde.StatusNotifierWatcher`。

use std::path::Path;
use std::sync::mpsc::Sender;

use ksni::menu::{MenuItem, StandardItem};
use ksni::{Icon, Tray, TrayService};

/// 托盘发给主线程的命令。
#[derive(Clone, Copy, Debug)]
pub enum TrayCommand {
    Show,
    Quit,
}

struct DbxTray {
    tx: Sender<TrayCommand>,
    icon: Option<Icon>,
}

impl Tray for DbxTray {
    fn id(&self) -> String {
        "com.dbx.desktop".to_string()
    }

    fn title(&self) -> String {
        "DBX".to_string()
    }

    fn icon_name(&self) -> String {
        "dbx".to_string()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icon.clone().map(|icon| vec![icon]).unwrap_or_default()
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let show_tx = self.tx.clone();
        let quit_tx = self.tx.clone();
        let show = StandardItem {
            label: "显示主窗口".to_string(),
            activate: Box::new(move |_| {
                let _ = show_tx.send(TrayCommand::Show);
            }),
            ..Default::default()
        };
        let quit = StandardItem {
            label: "退出 DBX".to_string(),
            activate: Box::new(move |_| {
                let _ = quit_tx.send(TrayCommand::Quit);
            }),
            ..Default::default()
        };
        vec![show.into(), MenuItem::Separator, quit.into()]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.tx.send(TrayCommand::Show);
    }
}

/// 启动托盘服务（在后台线程跑 dbus 循环）。返回 false 表示初始化失败（不影响主程序）。
pub fn spawn(icon_path: Option<&Path>, tx: Sender<TrayCommand>) -> bool {
    let icon = icon_path.and_then(load_icon);
    if icon.is_none() {
        eprintln!("[dbx-shell] 托盘图标加载失败，使用主题图标名 dbx");
    }
    let service = TrayService::new(DbxTray { tx, icon });
    service.spawn();
    true
}

fn load_icon(path: &Path) -> Option<Icon> {
    let image = image::open(path).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    let mut data = Vec::with_capacity((width * height * 4) as usize);
    for pixel in image.pixels() {
        let [r, g, b, a] = pixel.0;
        // SNI 要求 ARGB32（网络字节序）
        data.extend_from_slice(&[a, r, g, b]);
    }
    Some(Icon { width: width as i32, height: height as i32, data })
}
