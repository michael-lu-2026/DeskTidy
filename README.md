# DeskTidy

Windows 桌面收纳与快速启动。页面下面是分类，分类下面是项目。

## 开发

需要 Node.js、Rust stable（MSVC）和 WebView2。

```bash
npm install
npm run tauri dev
```

发行安装包：

```bash
npm run tauri build
```

退出请用托盘「退出」。关掉面板只是隐藏。

## 数据

普通模式写在 `%APPDATA%\DeskTidy\`（`data.json`、`settings.json`、`window.json`），图标和日志在 `%LOCALAPPDATA%\DeskTidy\`。

在 exe 旁边放一个空文件 `portable.flag` 后，数据改写到 exe 旁的 `data\`。
