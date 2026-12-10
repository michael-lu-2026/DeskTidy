<h1><img src="images/logo.png" width="48" alt="Black cat" align="absmiddle" />&nbsp;DeskTidy</h1>

**English** | [简体中文](README.zh-CN.md)

> A Windows desktop organizer and quick launcher. Minimal by design: simple to look at, simple to use, and it never turns a simple thing into a complicated one.

DeskTidy gathers your everyday programs, files, folders and URLs into a single panel, arranged by page, category and item. Summon it with one keystroke, and it tucks itself away when you are done, so your desktop stays clean.

Small on disk, and quiet in the background. The installer is about 2.9 MB. Left running, it uses about 15 MB of memory, and CPU use stays at 0%.

## Features

### Quick-launch panel

- **Many ways to add items**: drag files or shortcuts onto the panel; right-click in File Explorer and choose "Add to Tidy", then pick a category; or drop files onto the black cat on your desktop and pick a category when you let go.
- **Subdivided, freely arranged categories**: split a page into categories, break them down further, and drag them wherever you like.
- **Folders as categories**: add a frequently used folder as a live folder and open it to see its files and subfolders. When files are added to or removed from the folder, the panel syncs automatically, with no manual refresh.
- **Quick search**: type a keyword to jump straight to the item you want.

Category cards can sit anywhere on the panel, laid out the way you work:

<p align="center">
  <img src="images/0007.jpg" width="80%" alt="Categories placed freely on the panel" />
</p>

### Floater (the black cat)

- One click brings up the panel.
- Turn it on or off any time from Settings or the tray menu.
- Drag an exe, document or shortcut onto the cat to add it to the panel right away.

### Skins

- Follows the system by default: Mist Blue by day, Midnight by night, with the panel at 90% opacity.
- Change the skin, accent color or opacity and the panel updates instantly, so what you tweak is what you see.

<p align="center">
  <img src="images/0001.jpg" width="48%" alt="Light skin, 46% opacity" />
  <img src="images/0002.jpg" width="48%" alt="Dark skin, 90% opacity" />
</p>

- Load any image as the panel background, then use the opacity slider to balance a clearer picture against clearer icons.

<p align="center">
  <img src="images/0003.jpg" width="80%" alt="Custom background image" />
</p>

- Several material styles, including Liquid Glass, Clear Glass and Frosted Glass, switchable at any time.

<p align="center">
  <img src="images/0008.jpg" width="48%" alt="Liquid Glass" />
  <img src="images/0009.jpg" width="48%" alt="Liquid Glass" />
</p>

### More

- Custom app name (shown at the top left of the panel, "Tidy" by default).
- 18 interface languages.
- Tray menu: Show Panel, Floater, Settings, Launch at Startup.

## Download and usage

1. Download the latest installer from [Releases](https://github.com/michael-lu-2026/DeskTidy/releases) and install it (Windows 10 / 11).
2. Press `Alt+Space` to show the panel by default. You can change it under "Settings → Triggers".
3. Closing the panel only hides it. To quit, use "Exit" in the tray menu.

**Right-click Quick Add**: turn on "Right-click Quick Add" under "Settings → General", then right-click an exe, document or shortcut and choose "Add to Tidy". On Windows 11 this entry is in the classic menu under "Show more options".

## Data

In normal mode, data is stored in `%APPDATA%\DeskTidy\` (`data.json`, `settings.json`, `window.json`), and icons and logs in `%LOCALAPPDATA%\DeskTidy\`.

Put an empty file named `portable.flag` next to the exe and the data moves to a `data\` folder beside it (portable mode).

## Development

Requires Node.js, Rust stable (MSVC) and WebView2.

```bash
npm install
npm run tauri dev
```

Build the installer:

```bash
npm run pack
```

## License

Released under the [MIT License](LICENSE).

## License

Released under the [MIT License](LICENSE).

---

If DeskTidy works well for you, please consider giving it a [Star ⭐](https://github.com/michael-lu-2026/DeskTidy) so more people who need it can find it. For an independently maintained project, that is the best motivation.
