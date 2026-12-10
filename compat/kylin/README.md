# 麒麟 V10 / UOS 兼容桌面包（A 方案）

把 dbx 装进国产信创桌面（银河麒麟 V10 SP1、统信 UOS 20）的运行方案：

```
DBX/
├── bin/dbx-desktop      GTK3 + WebKitGTK 4.0 外壳（glibc ≤ 2.31，系统库只有 gtk3/soup2/webkit4.0）
├── libexec/dbx-web-bin  静态 musl 的 dbx-web 后端（零 glibc 依赖）
├── share/dbx/dist/      WebKit 2.38 降级后的前端产物
└── share/icons/dbx.png
```

桌面壳负责：固定回环端口起后端（`DBX_BIND_ADDR=127.0.0.1` + 一次性随机口令）、用会话 cookie 免密进入、外链交系统浏览器、下载走 GTK 另存对话框、单实例（`com.dbx.desktop`）。
后端能力、数据库驱动、AI、MCP 全部来自既有 `dbx-web`，与桌面版同一套代码。

## 为什么不是「直接编译 Tauri 包」

Tauri 2 在 Linux 上绑定 `webkit2gtk-4.1` + `libsoup3`，麒麟/UOS 只有 `webkit2gtk-4.0` + `libsoup2.4`；官方 Linux 产物还在 Ubuntu 22.04（glibc 2.35）上构建。要原样跑起来必须 vendor 并降级 `webkit2gtk-sys`/`webkit2gtk`/`wry`/`tauri`，长期 rebase 成本高。A 方案改成「静态后端 + 系统 WebKit 外壳」，构建是分钟级，且后端零 glibc 依赖。

## 目录

| 路径 | 作用 |
| --- | --- |
| `shell/` | 独立 workspace 的 Rust 外壳（不能进根 workspace：`webkit2gtk-sys` 与 vendored wry 的 `links` 冲突） |
| `build-shell.sh` | 在 `debian:bullseye` 容器里编译外壳 + ELF 门禁 |
| `package.sh` | 组装便携包、自解压安装器、SHA256 + 三重 ELF 门禁 |
| `installer.sh` | 自解压安装器模板（XDG 用户态安装、`.desktop`、`uninstall`） |
| `../../scripts/kylin/` | 前端降级构建链（`vite.kylin.config.ts` + 产物改写 + JSC 门禁） |

## 构建环境要点（踩过的坑）

- **bullseye 已 EOL**：`deb.debian.org/debian-security` 里 bullseye 的包索引还在但文件已归档，直接 `apt-get install` 会刷一屏 404。构建与冒烟容器都改成 `archive.debian.org` + `Acquire::Check-Valid-Until "false"`，同时也让 glibc 2.31 基线与包版本完全可复现。
- **gtk-rs 0.15 / webkit2gtk 0.18 的 API 与新版差异**：`webkit2gtk` 没有 `prelude`（trait 直接在 crate 根）；`WebContext::default()` 是「取默认上下文」的 getter，返回 `Option`，要用 `WebContext::new()`；`soup2` 的库名是 `soup`；`PolicyDecision` 只能 downcast 到 `NavigationPolicyDecision`（`NavigationAction` 不是 GObject）；`glib 0.15` 没有 `Propagation`，信号用 `glib::signal::Inhibit(bool)`。
- **GApplication 会解析 argv**：外壳参数（`--ui-smoke` 等）必须先自己消化，再 `app.run_with_args(&["dbx-desktop"])`，否则 GApplication 会以 `Unknown option` 退出；退出也必须用 `app.quit()`，`gtk::main_quit()` 对 GtkApplication 不生效（CI 上表现为超时挂死）。
- **无头冒烟**：`xvfb-run + dbus-run-session`，探针结果通过 `document.title` 回传（不依赖 javascriptcore 绑定），并带 45s watchdog。

## 本地出包

```bash
# 1) 前端（WebKit 2.38 目标 + color-mix/MQ4 降级 + 解析期门禁）
pnpm kylin:build                     # = vite.kylin.config.ts + patch + verify

# 2) 外壳（需要 docker；容器内已完成 glibc/链接门禁）
bash compat/kylin/build-shell.sh amd64  out/dbx-desktop.amd64
bash compat/kylin/build-shell.sh aarch64 out/dbx-desktop.aarch64

# 3) 后端：直接取官方静态 musl 产物（与仓库版本对齐）
gh release download v0.6.16 --repo t8y2/dbx \
  --pattern "DBX_0.6.16_x64-browser-static.tar.gz" --dir /tmp/dbx-static
tar -xzf /tmp/dbx-static/DBX_0.6.16_x64-browser-static.tar.gz -C /tmp/dbx-static/x64
WEB_BIN=$(find /tmp/dbx-static/x64 -name dbx-web-bin | head -1)

# 4) 组装（ELf 门禁在容器内跑，宿主没有 readelf）
docker run --rm -v "$PWD:/w" -w /w debian:bullseye bash -lc '
  apt-get update && apt-get install -y --no-install-recommends binutils file >/dev/null
  bash compat/kylin/package.sh --version 0.6.16 --arch amd64 \
    --shell out/dbx-desktop.amd64 --web-bin '$WEB_BIN' \
    --dist dist-kylin --icon src-tauri/icons/128x128.png --out out/kylin'
```

产物：

- `DBX-<ver>-linux-<arch>-kylin.tar.gz`：解压即用，`./DBX/bin/dbx-desktop`
- `DBX-<ver>-linux-<arch>-installer`：自解压安装器，落到 `$XDG_DATA_HOME/com.dbx.desktop/app`，写 `.desktop`，生成 `uninstall`
- `SHA256SUMS-<arch>.txt`

## CI

- `.github/workflows/kylin-shell.yml`：只编译外壳（双架构），用于快速迭代
- `.github/workflows/kylin-compat.yml`：前端降级 → 静态 musl 后端 → 外壳 → 打包 → 容器内 `--smoke-test`/`--ui-smoke` → 上传/发布

> fork 仓库需要在 Settings → Actions 里启用 Actions，否则 `workflow_dispatch` 会返回 `Actions has been disabled for this repository`。

## 实机验收

```bash
# 装包
./DBX-0.6.16-linux-amd64-installer
# 基线（glibc / webkit4.0 / bwrap / 输入法 / 字体 / 产物 ELF 门禁）
./scripts/kylin-baseline-check.sh --tarball DBX-0.6.16-linux-amd64-kylin.tar.gz
```

要点：麒麟上 `bubblewrap` 常缺非特权 userns，外壳冒烟会带 `WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1`；显卡驱动异常时加 `WEBKIT_DISABLE_DMABUF_RENDERER=1`（与 `src-tauri` 既有 workaround 一致）。

## 已知边界

- 托盘、应用内自动更新、`dbx://` 深链与 `.sql` 文件关联尚未接（外壳目前只做窗口/下载/外链/单实例）。
- 固定端口优先（4224..4233）：源稳定才能保住 `localStorage` 里的主题与面板设置；端口被占用时退到临时端口，配置缓存会重置。
- 前端降级只静态化可求值的 `color-mix()`；9 条运行期变量的 mix 只剩 `@supports` 守卫值（麒麟上为缺省而非错色）。
- `@container`（15 处）在 JSC 2.38 不支持，容器查询样式会退化为「不分容器」。
