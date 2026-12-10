<h1><img src="images/logo.png" width="48" alt="小黑猫" align="absmiddle" />&nbsp;DeskTidy</h1>

[English](README.md) | **简体中文**

> 一款 Windows 桌面收纳与快速启动工具。极简风，看着简单，用着也简单，不把简单的事情复杂化。

本应用把常用的程序、文件、文件夹和网址收进一块面板，按页面、分类、项目来放。需要时一键呼出，用完自动收起，桌面始终保持干净。

体积很小，挂在后台几乎没有存在感。安装包 2.9 MB，驻留内存约 15 MB，CPU 占用保持在 0%。

## 主要功能

### 快捷面板启动器

- **多种添加方式**：直接拖放文件或快捷方式到面板；在资源管理器里右键选择“添加到 Tidy”，再选分类；也可以把文件拖到桌面上的小黑猫身上，松手后选择分类。
- **分类可细分、可自由摆放**：同一页里分出不同的分类，分类可以进一步细分，位置随意拖放，按自己的习惯摆。
- **文件夹也能做分类**：把常用的文件夹添加为实时文件夹，点开即可看到里面的文件和子文件夹；文件夹里的内容增加或删除后，面板会自动同步，不用手动刷新。
- **快速搜索**：输入关键字即可定位到要找的项目。

分类卡片可以放在面板的任何位置，完全按个人习惯排布：

<p align="center">
  <img src="images/0007.jpg" width="80%" alt="分类与自由摆放" />
</p>

### 悬浮窗（小黑猫）

- 点一下就呼出面板。
- 可以在“设置”或托盘菜单里随时开关。
- 把 exe、文档或快捷方式拖到猫身上，就能快速添加到面板。

### 外观皮肤

- 默认跟随系统：白天用雾蓝，夜晚用午夜，面板透明度 90%。
- 调节皮肤、强调色、透明度时，面板会立刻跟着变化，所调即所见。

<p align="center">
  <img src="images/0001.jpg" width="48%" alt="浅色皮肤，透明度 46%" />
  <img src="images/0002.jpg" width="48%" alt="深色皮肤，透明度 90%" />
</p>

- 可以加载任意图片作为面板背景，再用透明度滑块在“图片更清晰”和“图标更清楚”之间找平衡。

<p align="center">
  <img src="images/0003.jpg" width="80%" alt="自定义背景图效果" />
</p>

- 支持液态玻璃、透明玻璃、毛玻璃等多种材质风格，可随时切换。

<p align="center">
  <img src="images/0008.jpg" width="48%" alt="液态玻璃" />
  <img src="images/0009.jpg" width="48%" alt="液态玻璃" />
</p>

### 其他

- 程序名称可自定义（显示在面板左上角，默认 Tidy）。
- 支持 18 种界面语言。
- 托盘菜单：显示面板、悬浮窗、设置、开机启动。

## 下载与使用

1. 到 [Releases](https://github.com/michael-lu-2026/DeskTidy/releases) 下载最新的安装包并安装（Windows 10 / 11）。
2. 默认用 `Alt+Space` 呼出面板，可以在“设置 → 呼出方式”里修改。
3. 关掉面板只是隐藏，退出请用托盘菜单的“退出”。

**右键快速添加**：在“设置 → 常规”里打开“右键快速添加”后，在 exe、文档或快捷方式上点右键，选择“添加到 Tidy”。Windows 11 里这一项在“显示更多选项”的经典菜单中。

## 数据

普通模式写在 `%APPDATA%\DeskTidy\`（`data.json`、`settings.json`、`window.json`），图标和日志在 `%LOCALAPPDATA%\DeskTidy\`。

在 exe 旁边放一个空文件 `portable.flag` 后，数据改写到 exe 旁的 `data\`（便携模式）。

## 开发

需要 Node.js、Rust stable（MSVC）和 WebView2。

```bash
npm install
npm run tauri dev
```

打包安装程序：

```bash
npm run pack
```

## 许可证

基于 [MIT 许可证](LICENSE) 发布。

## 许可证

基于 [MIT 许可证](LICENSE) 发布。

---

如果 DeskTidy 用着顺手，您不妨点个 [Star ⭐](https://github.com/michael-lu-2026/DeskTidy)，让更多需要它的人找到。对一个独立维护的项目来说，这是最大的动力。
