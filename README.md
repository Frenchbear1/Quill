<p align="center">
  <img src="public/quill.svg" width="88" alt="Quill logo" />
</p>

<h1 align="center">Quill</h1>

<p align="center">A lightweight, polished file explorer for Windows.<br/>Folders open instantly, and it barely uses any memory.</p>

<p align="center"><img src="docs/screenshot.png" alt="Quill showing a Documents folder with a code preview" width="880" /></p>

## Download

Grab the latest build from [Releases](https://github.com/Frenchbear1/Quill/releases) or from the newest run on the [Actions tab](https://github.com/Frenchbear1/Quill/actions):

- **Quill_x.y.z_x64-setup.exe**: the installer (about 5 MB, no admin rights needed)
- **Quill_x.y.z_x64_en-US.msi**: an MSI installer, if you prefer
- **Quill-portable.exe**: a single file you can run from anywhere

Quill needs Windows 10 or 11. It uses the WebView2 runtime that already ships with Windows; the installer fetches it if it's missing.

## What it does

- **Instant folders.** The Rust engine reads folders with `FindFirstFileExW` (basic info, large fetch), sorts them in Rust and streams the first screenful immediately. Only the rows you can see are drawn, so a folder with 100,000 files scrolls as smoothly as one with 10.
- **Home page** with **Jump back in** and **Recent**. Quill learns which files and folders you use (how often, how recently, what time of day, what you open after what) and suggests them, with a short reason for each. Recent shows new files the moment they land in Downloads, Desktop or Documents (or on any drive, if you turn that on) plus files you've opened in any app. It never scans your disk, and everything stays in a small file on your PC. Pause it or clear it in Settings.
- **Edit text and code right in the preview pane.** Click **Edit** (or double-click the preview) for a full code editor with syntax colours, find and replace, and Ctrl+S to save. It keeps each file's encoding and line endings exactly as they were, warns you if another app changed the file, and asks before throwing away unsaved work. The expand button fills the window. The editor only loads the first time you use it.
- **Built-in terminal** on the right. Press the terminal button (or Ctrl+`) and you're already in the folder you're looking at. It runs your real shell (PowerShell 7, Windows PowerShell, Command Prompt, Git Bash or WSL) with several tabs, themes, fonts, cursor styles and a see-through background. **Presets** are one-tap buttons like "Claude" that open a terminal and run the command for you; each can use a fixed folder, a different shell, or run as admin in its own window. A "Go to <folder>" button follows you as you browse. Ctrl+C copies when text is selected, Ctrl+V pastes, and right-click copies or pastes.
- **Search inside files.** Flip the search box to **In files** (Alt+I) to search the text of your documents (PDF, Word, Excel, PowerPoint, OpenDocument, HTML, Markdown, text and code) as you type, with the same search types as Findly: All words, Any word, Exact phrase, Near, and Boolean (AND, OR, NOT, brackets), plus `-word`, `"phrases"`, `word*`, `type:pdf`, and Anywhere / Headings / Captions / Body. Results show the matching line, PDFs open at the right page, and the preview highlights your words. A SQLite full-text index keeps it instant; it covers Documents, Desktop and Downloads (add more in Settings), builds quietly in the background at low priority, skips system folders and OneDrive online-only files, and keeps itself up to date.
- **Eight views, grouped like File Explorer.** Extra large, large, medium and small icons, List, Details, Tiles and Content (which shows the first words of each document). Group by name, date (Today, Yesterday, Earlier this week, Last month…), type, kind or size; click a group's heading to fold it, double-click to select it. Tap the view button to pick a view, or press it and slide up or down to change views as you move. Ctrl + mouse wheel works too. **Every folder remembers its own view and grouping**, and Downloads starts out grouped by date.
- **Streamline, built in.** Open your GitHub projects folder (or click **Projects** in the sidebar) and it becomes a project manager: every repository with its status (up to date, changes here, to push, behind), **Play** (works out how each project runs, the same way Streamline does, and runs it in Quill's terminal or opens its website, Pages or latest release), **Update Local GitHub** (downloads what's new and never overwrites your work; paused projects list the exact files in the way, with Move out, Delete and Undo edit), and your editors under the ▾. Switch between GitHub accounts, sign in with another one, or sign out from the account button. Nothing runs in the background: git and gh only run while you use it. Settings and Play setups from Streamline come over automatically.
  - **One project at a time:** the cloud button on a project asks GitHub about just that one and lists what changed. **Get** brings over a single file (never one you've edited), **Pull all** brings in everything.
  - **Add** downloads any of your repositories that aren't on this computer yet, or one from a GitHub link.
  - **Upload** commits and pushes a project's changes, or any files you pick (right-click → Upload to a GitHub project). It previews exactly what will go up, leaves out dependencies, build output and secrets like .env, and never sweeps other staged work into the commit.
  - **Check that Play works** tries every project in the background; anything that fails gets a one-click **Fix with ChatGPT** prompt, and the reply is checked strictly (well-known programs only, one command per step, nothing outside the project) before it's saved.
  - **Share** writes a ChatGPT prompt for one friendly page that walks someone non-technical through getting your project, plus an optional zip without the junk, saved in "_Share pages".
- **Gallery, Recycle Bin, OneDrive and iCloud.** Gallery shows every photo and video in Pictures, OneDrive Pictures and iCloud Photos, newest first and grouped by date. The Recycle Bin page lets you restore things, delete them for good, or empty it. OneDrive (personal and work), iCloud Drive and iCloud Photos appear in the sidebar when they're set up.
- **A sidebar you arrange.** Make your own groups that fold like dropdowns, pin any file or folder into any group, drag items and headings to reorder them, rename entries, and hide the built-in ones you don't use (right-click the sidebar to bring them back).
- **Your own icons.** Give any file or folder a colour and an emoji badge (right-click → Customize icon), pick a colour for all folders, and choose Quill's icons, the icons Windows shows, or simple outlines.
- **A + button** for new folders, text and Markdown files, and Word, Excel and PowerPoint documents (made from the apps' own blank templates, like Explorer's New menu).
- **Tabs** you can drag to reorder, middle-click to close, and that come back next time you open Quill.
- **Search as you type.** Typing filters the current folder instantly. Press Enter to search every subfolder too. Wildcards work: `*.pdf`, `IMG_2024*`.
- **Preview pane** (Alt+P) for images, video, audio, PDFs and text or code with syntax highlighting. Folders show their size as it's counted.
- **Your own right-click menu**, matching Quill's look, with **Open with** listing the apps Windows knows for that file type, icons included. **More Windows options** (or Shift+right-click) opens the full Windows menu, so extras like 7-Zip still work.
- **Copy, cut and paste** that work with File Explorer in both directions, with progress, cancel, and a clear choice when names clash (replace, keep both, skip).
- **Drag and drop** onto folders, the sidebar, the path bar or a tab (hover a tab to switch to it). Drop files in from Explorer or the desktop too.
- **Undo** (Ctrl+Z) for moves, copies, renames, new items and Recycle Bin deletes.
- **Bulk rename** (select several items, press F2): find and replace, regular expressions, numbering patterns like `Trip {nnn}`, and letter case, with a live preview.
- **Command palette** (Ctrl+K) to run any command or jump to any folder.
- **Light and dark themes**, Mica on Windows 11, and your Windows accent colour (or pick one).
- **Plugins** that only load the first time you use them.

## Make Quill your default file manager

Open **Settings → Default file manager** and turn on **Open folders in Quill instead of File Explorer**. After that, double-clicking a folder or drive, pressing Win+E and the taskbar's File Explorer button all open Quill. Control Panel, the Recycle Bin and Windows' own Save and Open boxes still use Explorer. It only changes settings for your account (no admin needed), you can turn it off the same way, and uninstalling Quill turns it off too. If you use the portable exe, turn it off before deleting it.

## Keyboard shortcuts

Every shortcut can be changed in **Settings → Keyboard shortcuts**: click + next to a command and press the keys you want. Commands without a shortcut (like running a terminal preset or making a Word document) can get one too.

| Action | Keys |
| --- | --- |
| Command palette | Ctrl+K |
| Save (in the editor) | Ctrl+S |
| New tab, close tab, reopen closed tab | Ctrl+T, Ctrl+W, Ctrl+Shift+T |
| Switch tabs | Ctrl+Tab, Ctrl+1 to Ctrl+9 |
| Back, forward, up | Alt+Left, Alt+Right, Alt+Up (or Backspace); or tap the arrows button, or press it and slide onto one |
| Edit the path | Ctrl+L |
| Search | Ctrl+F |
| Rename | F2 |
| Delete, delete permanently | Delete, Shift+Delete |
| New folder, new text document | Ctrl+Shift+N, Ctrl+Alt+N |
| Copy path | Ctrl+Shift+C |
| Show hidden items | Ctrl+H |
| Preview pane | Alt+P |
| Views (extra large icons … content) | Ctrl+Shift+1 to Ctrl+Shift+8, or Ctrl + mouse wheel |
| Properties | Alt+Enter |
| Terminal here (show or hide) | Ctrl+` |
| New terminal tab here | Ctrl+Shift+` |
| Switch search between names and inside files | Alt+I |
| Pin folder to sidebar | Ctrl+D |
| Settings | Ctrl+, |

Typing letters in the file list jumps to the first matching name.

## Plugins

A plugin is a folder with a `manifest.json` and a JavaScript module. Put it in:

```
%APPDATA%\io.github.frenchbear1.quill\plugins\
```

(Settings has an **Open plugins folder** button.) Quill reads the manifests at startup but doesn't load a plugin's code until you first use one of its commands.

```json
{
  "id": "word-count",
  "name": "Word count",
  "version": "1.0.0",
  "main": "main.js",
  "commands": [
    { "id": "count", "title": "Count words", "contextMenu": { "when": "file", "extensions": ["txt", "md"] } }
  ]
}
```

```js
export const commands = {
  async count(quill) {
    const text = await quill.readText(quill.selection()[0]);
    quill.toast(`${text.split(/\s+/).filter(Boolean).length} words`);
  },
};
```

Commands appear in the command palette, and in the right-click menu when `contextMenu` matches (`when` is `file`, `folder` or `any`). Each command gets a `quill` object with:

| Member | What it does |
| --- | --- |
| `selection()` | Full paths of the selected items |
| `currentFolder()` | Path of the open folder |
| `navigate(path)`, `openTab(path)` | Go to a folder |
| `refresh()` | Reload the folder |
| `readText(path)`, `writeText(path, text)` | Read or write a text file |
| `open(path)` | Open with the default app |
| `toast(text, kind?)` | Show a message (`info`, `success` or `error`) |
| `invoke(command, args)` | Call any of Quill's backend commands |

Two working examples are in [`plugins/`](plugins).

## Building it yourself

You need [Node.js 20+](https://nodejs.org), [Rust](https://rustup.rs) and the [Tauri prerequisites for Windows](https://tauri.app/start/prerequisites/) (Microsoft C++ Build Tools).

```powershell
git clone https://github.com/Frenchbear1/Quill.git
cd Quill
npm install
npm run tauri dev      # run with live reload
npm run tauri build    # make the installer in src-tauri\target\release\bundle
```

Every push to `main` builds and tests Quill on Windows with GitHub Actions, launches it for a quick smoke test, and updates the release for the current version. To start a new release, bump `version` in `src-tauri/tauri.conf.json` (and `package.json`).

## How it's put together

```
src-tauri/src/
  listing.rs    fast directory reads + natural sort
  ops.rs        copy/move with progress, Recycle Bin, rename, bulk rename
  usage.rs      learns what you use (frecency + time-of-day + sequences)
  index.rs      full-text search index (SQLite FTS5) and query parser
  extract.rs    reads text from PDF, Office, OpenDocument, HTML, RTF, text
  term.rs       terminal sessions on ConPTY
  recents.rs    new-file watcher for Recent
  search.rs     streaming recursive search
  watcher.rs    live folder updates (ReadDirectoryChangesW via notify)
  newfile.rs    blank documents for the + menu (the apps' ShellNew templates)
  protocol.rs   quill:// for icons, thumbnails and plugin files
  projects/     Streamline inside Quill: status, Play, Update Local GitHub, sign-in
  win/          Windows shell: Open with, native menu, icons, clipboard, drives,
                default file manager switch
src/
  lib/store.svelte.ts   tabs, selection, settings
  lib/actions.ts        everything you can do to files
  lib/views.ts          views and Explorer-style grouping
  lib/sidebar.svelte.ts your sidebar groups and pins
  lib/looks.svelte.ts   custom icon colours and badges
  lib/commands.ts       every command and its (rebindable) shortcut
  lib/components/       the interface
```

The UI is Svelte 5 with no UI framework. The Rust side is about 6,500 lines. Quill was built from scratch, with ideas taken from open source explorers like Explorer++, Double Commander and Total Commander. Thanks to them.

## License

[MIT](LICENSE) © 2026 David LaBarre
