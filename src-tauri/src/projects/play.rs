//! The Play button (ported from Streamline): works out how a project runs.
//! Scripted projects get a `Streamline-Play.bat` (the same file Streamline writes,
//! kept out of Git through .git/info/exclude), which Quill runs in its terminal
//! so you see the output and can stop it.

use serde::Serialize;
use std::path::{Path, PathBuf};

pub const BAT_NAME: &str = "Streamline-Play.bat";
const MARKER: &str = "streamline-launcher";

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// launcher | node | python | dotnet | rust | go | flutter | exe | extension | html | custom | none
    pub kind: String,
    /// existing | script | exe | extension | open-file | serve | none
    pub action: String,
    pub label: String,
    pub detail: String,
    pub can_play: bool,
    pub port: Option<u16>,
    pub stop_file: Option<String>,
    pub notes: Vec<String>,
}

#[derive(Clone, Default)]
struct Step {
    say: String,
    cmd: String,
    cwd: Option<String>,
    skip_if_exists: Option<String>,
}

#[derive(Clone, Default)]
pub struct Plan {
    s: Summary,
    name: String,
    #[allow(dead_code)]
    dir: PathBuf,
    /// prerequisite programs (exe, name, install hint)
    prereqs: Vec<(String, String, String)>,
    install: Option<(String, Vec<String>)>, // folder to check, install commands
    python_env: Option<Option<String>>,     // Some(depsFile?)
    custom_steps: Vec<Step>,
    run_cmd: Option<String>,
    run_python: Option<Vec<String>>,
    run_cwd: Option<String>,
    run_env: Vec<(String, String)>,
    auto_opens: bool,
    desktop: bool,
    file: Option<String>,
    exe: Option<PathBuf>,
    exclude: Vec<String>,
}

impl Plan {
    pub fn summary(&self) -> Summary {
        self.s.clone()
    }
}

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim_start_matches('\u{feff}').to_string())
}
fn has(dir: &Path, f: &str) -> bool {
    dir.join(f).exists()
}
fn files(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false)).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default()
}
fn json(p: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&read(p)?).ok()
}

fn hint(exe: &str) -> (String, String, String) {
    let (n, h) = match exe {
        "node" => ("Node.js", "winget install OpenJS.NodeJS.LTS"),
        "pnpm" => ("pnpm", "npm install -g pnpm"),
        "yarn" => ("Yarn", "npm install -g yarn"),
        "bun" => ("Bun", "winget install Oven-sh.Bun"),
        "dotnet" => (".NET SDK", "winget install Microsoft.DotNet.SDK.8"),
        "cargo" => ("Rust cargo", "winget install Rustlang.Rustup"),
        "go" => ("Go", "winget install GoLang.Go"),
        "flutter" => ("Flutter", "winget install Google.Flutter"),
        "python" => ("Python", "winget install Python.Python.3.12"),
        other => (other, "Install it, then try again"),
    };
    (exe.into(), n.into(), h.into())
}

fn is_ours(file: &Path) -> bool {
    read(file).map(|t| t.chars().take(400).collect::<String>().contains(MARKER)).unwrap_or(false)
}

fn existing_launcher(dir: &Path) -> Option<(String, Vec<String>, Option<String>)> {
    let good = ["start", "launch", "play", "run", "serve"];
    let bad = ["refresh", "update", "sync", "install", "uninstall", "build", "setup", "stop", "kill", "clean", "deploy", "publish", "test", "package", "release", "backup", "push", "pull"];
    let all = files(dir);
    let scripts: Vec<&String> = all.iter().filter(|n| {
        let l = n.to_lowercase();
        l.ends_with(".bat") || l.ends_with(".cmd") || l.ends_with(".vbs")
    }).collect();
    let mut c: Vec<(String, i32)> = scripts
        .iter()
        .filter(|n| {
            let l = n.to_lowercase();
            !l.starts_with("streamline-") || (l == BAT_NAME.to_lowercase() && !is_ours(&dir.join(n)))
        })
        .map(|n| {
            let l = n.to_lowercase();
            let score = if good.iter().any(|g| l.contains(g)) { 10 } else { 0 } - if bad.iter().any(|b| l.contains(b)) { 20 } else { 0 } + i32::from(l.ends_with(".bat"));
            ((*n).clone(), score)
        })
        .filter(|x| x.1 > 0)
        .collect();
    c.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let first = c.first()?.0.clone();
    let stop = scripts.iter().find(|n| {
        let l = n.to_lowercase();
        l.contains("stop") && !l.starts_with("streamline-")
    });
    Some((first, c[1..].iter().map(|x| x.0.clone()).collect(), stop.map(|s| (*s).clone())))
}

fn node_plan(dir: &Path, p: &mut Plan) -> bool {
    let Some(pkg) = json(&dir.join("package.json")) else { return false };
    let scripts = pkg.get("scripts").cloned().unwrap_or_default();
    let mut deps = serde_json::Map::new();
    for k in ["dependencies", "devDependencies"] {
        if let Some(m) = pkg.get(k).and_then(|v| v.as_object()) {
            deps.extend(m.clone());
        }
    }
    let dep = |n: &str| deps.contains_key(n);
    let pm = if has(dir, "pnpm-lock.yaml") {
        "pnpm"
    } else if has(dir, "yarn.lock") {
        "yarn"
    } else if has(dir, "bun.lockb") || has(dir, "bun.lock") {
        "bun"
    } else {
        "npm"
    };
    let desktop = dep("electron") || dep("@tauri-apps/cli");
    let order: &[&str] = if desktop || dep("expo") { &["start", "dev", "tauri:dev", "serve"] } else { &["dev", "start", "serve", "preview", "develop"] };
    let Some(key) = order.iter().find(|k| scripts.get(**k).is_some()) else {
        if dep("electron") && pkg.get("main").is_some() {
            p.s.label = "Electron app".into();
            p.run_cmd = Some("npx electron .".into());
            p.desktop = true;
        } else {
            return false;
        }
        return node_finish(dir, p, "npm");
    };
    let text = scripts[*key].as_str().unwrap_or("").to_string();
    let has_word = |w: &str| text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-').any(|t| t == w);
    let table: &[(bool, &str, Option<u16>, bool)] = &[
        (dep("expo") || has_word("expo"), "Expo (Metro bundler)", None, false),
        (dep("electron"), "Electron app", None, false),
        (dep("@tauri-apps/cli"), "Tauri app", None, false),
        (dep("next") || has_word("next"), "Next.js", Some(3000), false),
        (dep("vite") || has_word("vite"), "Vite", Some(5173), false),
        (dep("react-scripts"), "Create React App", Some(3000), true),
        (dep("astro") || has_word("astro"), "Astro", Some(4321), false),
        (dep("@sveltejs/kit"), "SvelteKit", Some(5173), false),
        (dep("nuxt"), "Nuxt", Some(3000), false),
        (dep("@angular/cli"), "Angular", Some(4200), false),
        (dep("gatsby"), "Gatsby", Some(8000), false),
        (dep("parcel") || has_word("parcel"), "Parcel", Some(1234), false),
        (dep("webpack-dev-server") || text.contains("webpack serve"), "Webpack dev server", Some(8080), false),
        (dep("express") || dep("fastify") || dep("koa"), "Node server", None, false),
    ];
    let (label, mut port, auto) = table.iter().find(|x| x.0).map(|x| (x.1, x.2, x.3)).unwrap_or(("Node app", None, false));
    for pre in ["--port=", "--port ", "-p ", "PORT="] {
        if let Some(i) = text.find(pre) {
            let n: String = text[i + pre.len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(v) = n.parse::<u16>() {
                if v >= 10 {
                    port = Some(v);
                }
            }
        }
    }
    p.s.label = label.into();
    p.s.port = port;
    p.auto_opens = auto;
    p.desktop = desktop || dep("expo");
    p.run_cmd = Some(if pm == "npm" && *key == "start" { "npm start".into() } else { format!("{pm} run {key}") });
    if label.starts_with("Expo") {
        p.s.notes.push("Expo starts the Metro bundler. Scan the QR code in the output with Expo Go on your phone.".into());
    }
    node_finish(dir, p, pm)
}

fn node_finish(dir: &Path, p: &mut Plan, pm: &str) -> bool {
    p.s.kind = "node".into();
    p.s.action = "script".into();
    p.prereqs.push(hint("node"));
    if pm != "npm" {
        p.prereqs.push(hint(pm));
    }
    // Installing must never create or rewrite a lock file (that would make the repo "dirty").
    let locked = match pm {
        "npm" => has(dir, "package-lock.json"),
        "pnpm" => has(dir, "pnpm-lock.yaml"),
        "yarn" => has(dir, "yarn.lock"),
        _ => has(dir, "bun.lock") || has(dir, "bun.lockb"),
    };
    let cmds: Vec<&str> = match pm {
        "npm" if locked => vec!["npm ci", "npm install --no-package-lock"],
        "npm" => vec!["npm install --no-package-lock"],
        "pnpm" if locked => vec!["pnpm install --frozen-lockfile", "pnpm install --no-lockfile"],
        "pnpm" => vec!["pnpm install --no-lockfile"],
        "yarn" => vec!["yarn install --frozen-lockfile", "yarn install --immutable", "yarn install"],
        _ => vec!["bun install --frozen-lockfile", "bun install"],
    };
    p.install = Some(("node_modules".into(), cmds.into_iter().map(String::from).collect()));
    p.exclude.push("node_modules/".into());
    p.s.detail = p.run_cmd.clone().unwrap_or_default();
    true
}

fn python_plan(dir: &Path, name: &str, p: &mut Plan) -> bool {
    let req = read(&dir.join("requirements.txt")).unwrap_or_default().to_lowercase();
    let pyproject = read(&dir.join("pyproject.toml"));
    let root_py: Vec<String> = files(dir).into_iter().filter(|f| f.to_lowercase().ends_with(".py")).collect();
    let deps_file = if has(dir, "requirements.txt") {
        Some("requirements.txt".to_string())
    } else if pyproject.as_deref().map(|t| t.contains("dependencies")).unwrap_or(false) {
        Some("pyproject.toml".to_string())
    } else {
        None
    };
    let mut label = "Python app";
    let run: Vec<String>;
    if has(dir, "manage.py") {
        run = vec!["manage.py".into(), "runserver".into()];
        label = "Django";
        p.s.port = Some(8000);
    } else {
        let stem = name.to_lowercase().replace([' ', '-'], "_") + ".py";
        let guess = ["main.py", "app.py", "run.py", "server.py", "start.py", "gui.py", "game.py", stem.as_str()];
        let mut entry = guess.iter().find_map(|g| root_py.iter().find(|r| r.eq_ignore_ascii_case(g)).cloned());
        if entry.is_none() && root_py.len() == 1 {
            entry = Some(root_py[0].clone());
        }
        if entry.is_none() && has(dir, "__main__.py") {
            entry = Some("__main__.py".into());
        }
        let Some(entry) = entry else { return false };
        let src = read(&dir.join(&entry)).unwrap_or_default().to_lowercase();
        if req.contains("streamlit") {
            run = vec!["-m".into(), "streamlit".into(), "run".into(), entry, "--server.headless".into(), "true".into()];
            label = "Streamlit";
            p.s.port = Some(8501);
        } else if src.contains("fastapi(") && !src.contains("uvicorn.run(") && req.contains("uvicorn") {
            run = vec!["-m".into(), "uvicorn".into(), format!("{}:app", entry.trim_end_matches(".py")), "--reload".into()];
            label = "FastAPI";
            p.s.port = Some(8000);
        } else {
            if req.contains("flask") || src.contains("flask(") {
                label = "Flask";
                p.s.port = Some(5000);
            } else if ["tkinter", "pygame", "pyqt", "pyside", "kivy", "customtkinter", "mainloop("].iter().any(|w| src.contains(w) || req.contains(w)) {
                label = "Python desktop app";
                p.desktop = true;
            }
            run = vec![entry];
        }
    }
    p.s.kind = "python".into();
    p.s.action = "script".into();
    p.s.label = label.into();
    p.s.detail = format!("python {}", run.join(" "));
    p.prereqs.push(hint("python"));
    p.exclude = if deps_file.is_some() { vec![".venv/".into(), "__pycache__/".into()] } else { vec!["__pycache__/".into()] };
    p.python_env = Some(deps_file);
    p.run_python = Some(run);
    true
}

fn dotnet_plan(dir: &Path, p: &mut Plan) -> bool {
    let all = files(dir);
    let is_app = |t: &str| t.contains("<OutputType>Exe") || t.contains("<OutputType>WinExe") || t.contains("Sdk=\"Microsoft.NET.Sdk.Web\"");
    let mut found: Option<(Vec<String>, bool)> = None;
    if let Some(cs) = all.iter().find(|f| f.to_lowercase().ends_with(".csproj")) {
        let t = read(&dir.join(cs)).unwrap_or_default();
        if !is_app(&t) {
            return false;
        }
        found = Some((vec!["run".into()], t.contains("Sdk.Web")));
    } else if let Some(sln) = all.iter().find(|f| f.to_lowercase().ends_with(".sln")) {
        let t = read(&dir.join(sln)).unwrap_or_default();
        for part in t.split('"') {
            if part.to_lowercase().ends_with(".csproj") {
                let rel = part.replace('\\', "/");
                let body = read(&dir.join(&rel)).unwrap_or_default();
                if is_app(&body) {
                    found = Some((vec!["run".into(), "--project".into(), rel], body.contains("Sdk.Web")));
                    break;
                }
            }
        }
    }
    let Some((args, web)) = found else { return false };
    p.s.kind = "dotnet".into();
    p.s.action = "script".into();
    p.s.label = if web { "ASP.NET app".into() } else { ".NET app".into() };
    let cmd = format!("dotnet {}", args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() }).collect::<Vec<_>>().join(" "));
    p.s.detail = cmd.clone();
    p.run_cmd = Some(cmd);
    p.desktop = !web;
    p.prereqs.push(hint("dotnet"));
    p.exclude = vec!["obj/".into(), "bin/Debug/".into(), "bin/Release/".into()];
    true
}

fn built_exe(dir: &Path, name: &str) -> Option<PathBuf> {
    let subs = ["", "dist", "app", "bin", "out", "release", "Release", "build", "build/Release", "bin/Release", "x64/Release", "dist/win-unpacked"];
    let skip = ["unins", "setup", "install", "update", "crash", "redist", "vcredist", "helper", "launcher_old"];
    let mut found = Vec::new();
    for sub in subs {
        let base = if sub.is_empty() { dir.to_path_buf() } else { dir.join(sub) };
        for f in files(&base) {
            let l = f.to_lowercase();
            if l.ends_with(".exe") && !skip.iter().any(|s| l.contains(s)) {
                found.push(base.join(f));
            }
        }
    }
    let clean = |s: &str| s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    let want = clean(name);
    if let Some(m) = found.iter().find(|f| clean(&f.file_stem().unwrap_or_default().to_string_lossy()) == want) {
        return Some(m.clone());
    }
    (found.len() == 1).then(|| found[0].clone())
}

/// Whether a page has to be served over http (ES modules, fetch, root-relative links…).
fn html_needs_server(dir: &Path, rel: &str) -> Vec<String> {
    let file = dir.join(rel);
    let root = file.parent().unwrap_or(dir).to_path_buf();
    let html: String = read(&file).unwrap_or_default().chars().take(400_000).collect();
    let low = html.to_lowercase();
    let mut why = Vec::new();
    if low.contains("type=\"module\"") || low.contains("type='module'") || low.contains("type=module") {
        why.push("uses ES modules".to_string());
    }
    if ["src=\"/", "href=\"/", "src='/", "href='/"].iter().any(|p| low.split(p).skip(1).any(|rest| !rest.starts_with('/'))) {
        why.push("uses root-relative links".to_string());
    }
    if low.contains("fetch(") || low.contains("xmlhttprequest") || low.contains("serviceworker") {
        why.push("loads data at runtime".to_string());
    }
    for part in low.split("<script").skip(1).take(12) {
        if let Some(i) = part.find("src=") {
            let src: String = part[i + 4..].trim_start_matches(['"', '\'']).chars().take_while(|c| !"\"' >".contains(*c)).collect();
            if src.contains(':') || src.is_empty() {
                continue;
            }
            let js: String = read(&root.join(src.split('?').next().unwrap_or(""))).unwrap_or_default().chars().take(300_000).collect();
            if js.contains("fetch(") || js.contains("XMLHttpRequest") || js.contains("serviceWorker") || js.contains("new Worker(") || (js.contains("import ") && js.contains(" from ")) {
                why.push("its scripts load files or modules".into());
                break;
            }
        }
    }
    why.dedup();
    why
}

fn html_plan(dir: &Path, p: &mut Plan) -> bool {
    let spots = ["index.html", "public/index.html", "docs/index.html", "dist/index.html", "build/index.html", "src/index.html"];
    let rel = spots.iter().find(|s| has(dir, s)).map(|s| s.to_string()).or_else(|| {
        let h: Vec<String> = files(dir).into_iter().filter(|f| f.to_lowercase().ends_with(".html") || f.to_lowercase().ends_with(".htm")).collect();
        (h.len() == 1).then(|| h[0].clone())
    });
    let Some(rel) = rel else { return false };
    html_set(dir, &rel, p);
    p.s.kind = "html".into();
    true
}

fn html_set(dir: &Path, rel: &str, p: &mut Plan) {
    let why = html_needs_server(dir, rel);
    let serve = !why.is_empty();
    p.s.action = if serve { "serve" } else { "open-file" }.into();
    p.s.label = if serve { "Web page (served locally)" } else { "Web page" }.into();
    p.s.detail = if serve { format!("Serves {rel} on localhost") } else { format!("Opens {rel}") };
    if serve {
        p.s.notes.push(format!("Served by Quill because it {}.", why.join(" and ")));
    }
    p.file = Some(rel.to_string());
}

/// A Play setup saved in Streamline (custom-plays.json), keyed by Streamline's project id.
pub fn custom_for(all: &serde_json::Value, path: &str) -> Option<serde_json::Value> {
    let key = streamline_id(path);
    all.get(&key).cloned()
}

/// sha1(lower-case path) first 10 hex characters, like Streamline.
pub fn streamline_id(path: &str) -> String {
    let p = if cfg!(windows) { path.to_lowercase() } else { path.to_string() };
    let p = p.trim_end_matches(['\\', '/']).to_string();
    let h = sha1(p.as_bytes());
    h.iter().map(|b| format!("{b:02x}")).collect::<String>()[..10].to_string()
}

fn custom_plan(dir: &Path, cfg: &serde_json::Value, p: &mut Plan) {
    p.s.kind = "custom".into();
    p.s.label = "Custom setup".into();
    if let Some(n) = cfg["notes"].as_str().filter(|s| !s.is_empty()) {
        p.s.notes.push(n.into());
    }
    let s = |v: &serde_json::Value| v.as_str().map(String::from);
    match cfg["kind"].as_str().unwrap_or("") {
        "open-file" => html_set(dir, &s(&cfg["file"]).unwrap_or_default(), p),
        "exe" => {
            let f = s(&cfg["file"]).unwrap_or_default();
            p.s.action = "exe".into();
            p.s.detail = f.clone();
            p.exe = Some(dir.join(f));
        }
        _ => {
            p.s.action = "script".into();
            p.run_cmd = s(&cfg["run"]["cmd"]);
            p.run_cwd = s(&cfg["run"]["cwd"]).filter(|x| !x.is_empty());
            if let Some(env) = cfg["run"]["env"].as_object() {
                p.run_env = env.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
            }
            p.s.detail = p.run_cmd.clone().unwrap_or_default();
            for n in cfg["needs"].as_array().into_iter().flatten() {
                let exe = s(&n["exe"]).unwrap_or_default();
                p.prereqs.push((exe.clone(), exe, s(&n["install"]).unwrap_or_else(|| "Install it, then try again".into())));
            }
            for st in cfg["setup"].as_array().into_iter().flatten() {
                p.custom_steps.push(Step {
                    say: s(&st["say"]).unwrap_or_else(|| "Setting up".into()),
                    cmd: s(&st["cmd"]).unwrap_or_default(),
                    cwd: s(&st["cwd"]).filter(|x| !x.is_empty()),
                    skip_if_exists: s(&st["skipIfExists"]).filter(|x| !x.is_empty()),
                });
            }
            if let Some(u) = cfg["openUrl"].as_str() {
                p.s.port = u.rsplit(':').next().and_then(|x| x.split('/').next()).and_then(|x| x.parse().ok());
            }
            p.desktop = cfg["opensWindow"].as_bool().unwrap_or(false);
        }
    }
    p.s.can_play = true;
}

/// Works out what Play means for a project. Never changes anything.
pub fn detect(dir: &Path, name: &str, custom: Option<serde_json::Value>) -> Plan {
    let mut p = Plan { name: name.into(), dir: dir.to_path_buf(), ..Default::default() };
    p.s.can_play = true;
    if !dir.is_dir() {
        p.s = Summary { kind: "none".into(), action: "none".into(), label: "Folder missing".into(), ..Default::default() };
        return p;
    }
    if let Some(cfg) = custom {
        custom_plan(dir, &cfg, &mut p);
        return p;
    }
    if let Some((file, others, stop)) = existing_launcher(dir) {
        p.s.kind = "launcher".into();
        p.s.action = "existing".into();
        p.s.label = "Your launcher".into();
        p.s.detail = file.clone();
        p.s.stop_file = stop;
        if !others.is_empty() {
            p.s.notes.push(format!("Other scripts here: {}", others.join(", ")));
        }
        p.file = Some(file);
        return p;
    }
    if node_plan(dir, &mut p) || python_plan(dir, name, &mut p) || dotnet_plan(dir, &mut p) {
        return p;
    }
    let simple = |p: &mut Plan, kind: &str, label: &str, cmd: &str, pre: &str, excl: &[&str], desktop: bool| {
        p.s.kind = kind.into();
        p.s.action = "script".into();
        p.s.label = label.into();
        p.s.detail = cmd.into();
        p.run_cmd = Some(cmd.into());
        p.prereqs.push(hint(pre));
        p.exclude = excl.iter().map(|s| s.to_string()).collect();
        p.desktop = desktop;
    };
    if has(dir, "Cargo.toml") {
        simple(&mut p, "rust", "Rust app", "cargo run", "cargo", &["target/"], true);
        p.s.notes.push("The first run compiles the project and can take a few minutes.".into());
        return p;
    }
    if has(dir, "go.mod") {
        simple(&mut p, "go", "Go app", "go run .", "go", &[], false);
        return p;
    }
    if read(&dir.join("pubspec.yaml")).map(|t| t.contains("flutter")).unwrap_or(false) {
        simple(&mut p, "flutter", "Flutter app", "flutter run -d windows", "flutter", &["build/", ".dart_tool/"], true);
        return p;
    }
    if let Some(exe) = built_exe(dir, name) {
        p.s.kind = "exe".into();
        p.s.action = "exe".into();
        p.s.label = "Built program".into();
        p.s.detail = exe.strip_prefix(dir).unwrap_or(&exe).to_string_lossy().into_owned();
        p.s.notes.push("Runs the program that's already built. Rebuild it yourself when you change the code.".into());
        p.exe = Some(exe);
        return p;
    }
    if json(&dir.join("manifest.json")).map(|m| m["manifest_version"].is_number()).unwrap_or(false) {
        p.s.kind = "extension".into();
        p.s.action = "extension".into();
        p.s.label = "Chrome extension".into();
        p.s.detail = "Opens chrome://extensions and this folder".into();
        p.s.notes.push("Turn on Developer mode, click \"Load unpacked\", and choose this project folder (it opens for you).".into());
        return p;
    }
    if html_plan(dir, &mut p) {
        return p;
    }
    p.s = Summary {
        kind: "none".into(),
        action: "none".into(),
        label: "No run step found".into(),
        detail: if has(dir, "package.json") { "package.json has no dev/start script".into() } else { String::new() },
        ..Default::default()
    };
    p
}

fn safe_title(s: &str) -> String {
    let t: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || " ._-".contains(*c)).collect();
    if t.trim().is_empty() { "Project".into() } else { t.trim().into() }
}

fn win_dir(d: &str) -> String {
    d.replace('/', "\\")
}

fn win_cmd(c: &str) -> String {
    match c.split_once(' ') {
        Some((first, rest)) => format!("{} {rest}", first.replace('/', "\\")),
        None => c.replace('/', "\\"),
    }
}

/// The same Streamline-Play.bat Streamline writes.
fn render_bat(p: &Plan) -> String {
    let mut l: Vec<String> = vec![
        "@echo off".into(),
        format!("rem {MARKER} v1 - generated by Streamline for the Play button. Safe to delete; it is recreated when needed."),
        "setlocal".into(),
        format!("title {}", safe_title(&p.name)),
        "cd /d \"%~dp0\"".into(),
    ];
    for (exe, name, h) in &p.prereqs {
        if exe == "python" {
            continue;
        }
        l.push(format!("where {exe} >nul 2>nul || (echo {name} is required but was not found. Install it with: {h} & goto :fail)"));
    }
    if let Some((dir, cmds)) = &p.install {
        l.push(format!("if not exist \"{dir}\" ("));
        l.push("  echo Installing dependencies, first run only...".into());
        l.push(format!("  {} || goto :fail", cmds.iter().map(|c| format!("call {c}")).collect::<Vec<_>>().join(" || ")));
        l.push(")".into());
    }
    for s in &p.custom_steps {
        let mut inner = vec![format!("echo {}", s.say)];
        if let Some(cwd) = &s.cwd {
            inner.push(format!("pushd \"%~dp0{}\" || goto :fail", win_dir(cwd)));
        }
        inner.push(format!("call {} || ({}goto :fail)", win_cmd(&s.cmd), if s.cwd.is_some() { "popd & " } else { "" }));
        if s.cwd.is_some() {
            inner.push("popd".into());
        }
        if let Some(skip) = &s.skip_if_exists {
            l.push(format!("if not exist \"{}\" (", win_dir(skip)));
            l.extend(inner.into_iter().map(|x| format!("  {x}")));
            l.push(")".into());
        } else {
            l.extend(inner);
        }
    }
    if let Some(deps) = &p.python_env {
        l.push("set \"PY=\"".into());
        l.push("where py >nul 2>nul && set \"PY=py -3\"".into());
        l.push("if not defined PY where python >nul 2>nul && set \"PY=python\"".into());
        l.push("if not defined PY (echo Python is required but was not found. Install it with: winget install Python.Python.3.12 & goto :fail)".into());
        if let Some(d) = deps {
            l.push("if not exist \".venv\\Scripts\\python.exe\" (".into());
            l.push("  echo Creating a private Python environment, first run only...".into());
            l.push("  %PY% -m venv .venv || goto :fail".into());
            l.push(")".into());
            let flag = if d == "requirements.txt" { "-r requirements.txt" } else { "-e ." };
            l.push(format!("fc /b \"{d}\" \".venv\\.streamline-deps\" >nul 2>nul || ("));
            l.push("  echo Installing dependencies...".into());
            l.push(format!("  \".venv\\Scripts\\python.exe\" -m pip install {flag} || goto :fail"));
            l.push(format!("  copy /y \"{d}\" \".venv\\.streamline-deps\" >nul"));
            l.push(")".into());
            l.push("set PY=\".venv\\Scripts\\python.exe\"".into());
        }
    }
    if let (Some(port), false, false) = (p.s.port, p.auto_opens, p.desktop) {
        l.push(format!("if not defined STREAMLINE start \"\" /min powershell -NoProfile -Command \"Start-Sleep 5; Start-Process http://localhost:{port}\""));
    }
    l.push(format!("echo Streamline: starting {}", safe_title(&p.name)));
    l.push("if defined STREAMLINE_DRY goto :dry".into());
    for (k, v) in &p.run_env {
        l.push(format!("set \"{k}={v}\""));
    }
    if let Some(cwd) = &p.run_cwd {
        l.push(format!("pushd \"%~dp0{}\" || goto :fail", win_dir(cwd)));
    }
    if let Some(py) = &p.run_python {
        l.push(format!("%PY% {}", py.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() }).collect::<Vec<_>>().join(" ")));
    } else if let Some(cmd) = &p.run_cmd {
        l.push(format!("call {}", if p.run_cwd.is_some() { win_cmd(cmd) } else { cmd.clone() }));
    }
    l.extend(
        [
            "if errorlevel 1 goto :fail",
            "goto :end",
            ":fail",
            "echo.",
            "echo Something went wrong. Read the messages above.",
            "if not defined STREAMLINE pause",
            "exit /b 1",
            ":dry",
            "echo Streamline: setup finished, nothing was started because this was only a check.",
            ":end",
            "if not defined STREAMLINE pause",
        ]
        .map(String::from),
    );
    l.join("\r\n") + "\r\n"
}

/// Keep generated files out of `git status` (local .git/info/exclude, never committed).
fn ensure_excluded(dir: &Path, patterns: &[String]) {
    let git_dir = dir.join(".git");
    if !git_dir.is_dir() || patterns.is_empty() {
        return;
    }
    let mut want = Vec::new();
    for pat in patterns {
        let probe = if pat.ends_with('/') { format!("{pat}.streamline-probe") } else { pat.clone() };
        if !super::proc::git(dir, &["check-ignore", "-q", "--", &probe], 20, None).ok() {
            want.push(pat.clone());
        }
    }
    if want.is_empty() {
        return;
    }
    let file = git_dir.join("info").join("exclude");
    let _ = std::fs::create_dir_all(file.parent().unwrap());
    let cur = read(&file).unwrap_or_default();
    let have: Vec<&str> = cur.lines().collect();
    let add: Vec<String> = want.into_iter().filter(|p| !have.contains(&p.as_str())).collect();
    if add.is_empty() {
        return;
    }
    let mut next = cur.clone();
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    if !cur.contains("# Added by Streamline") {
        next.push_str("# Added by Streamline (keeps generated launchers and dependencies out of \"git status\")\n");
    }
    next.push_str(&(add.join("\n") + "\n"));
    let _ = std::fs::write(file, next);
}

/// What the app should do to play it.
#[derive(Serialize)]
#[serde(tag = "how", rename_all = "camelCase")]
pub enum Go {
    /// run this file in a terminal tab (cmd), in this folder
    Terminal { file: String, cwd: String, title: String },
    Open { path: String },
    Url { url: String },
    Extension { dir: String },
    Nothing { reason: String },
}

pub fn prepare(dir: &Path, name: &str, custom: Option<serde_json::Value>) -> Result<Go, String> {
    let p = detect(dir, name, custom);
    let d = dir.to_string_lossy().into_owned();
    Ok(match p.s.action.as_str() {
        "existing" => Go::Terminal { file: p.file.unwrap_or_default(), cwd: d, title: name.into() },
        "script" => {
            let file = dir.join(BAT_NAME);
            let body = render_bat(&p);
            if !file.exists() || is_ours(&file) {
                if read(&file).as_deref() != Some(body.as_str()) {
                    std::fs::write(&file, body).map_err(|e| e.to_string())?;
                }
            }
            let mut ex = vec![BAT_NAME.to_string()];
            ex.extend(p.exclude.iter().cloned());
            ensure_excluded(dir, &ex);
            Go::Terminal { file: BAT_NAME.into(), cwd: d, title: name.into() }
        }
        "exe" => Go::Open { path: p.exe.map(|e| e.to_string_lossy().into_owned()).unwrap_or_default() },
        "open-file" => Go::Open { path: dir.join(p.file.unwrap_or_default()).to_string_lossy().into_owned() },
        "serve" => {
            let rel = p.file.unwrap_or_default();
            let root = dir.join(&rel).parent().map(Path::to_path_buf).unwrap_or(dir.to_path_buf());
            let port = super::serve::start(&root)?;
            let page = Path::new(&rel).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            Go::Url { url: format!("http://127.0.0.1:{port}/{page}") }
        }
        "extension" => Go::Extension { dir: d },
        _ => Go::Nothing { reason: if p.s.detail.is_empty() { p.s.label } else { format!("{}: {}", p.s.label, p.s.detail) } },
    })
}

// ------------------------------------------------------------------ sha1 (for Streamline's project ids)

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        h = [h[0].wrapping_add(a), h[1].wrapping_add(b), h[2].wrapping_add(c), h[3].wrapping_add(d), h[4].wrapping_add(e)];
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_matches() {
        let h: String = sha1(b"abc").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(h, "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn detects_common_projects() {
        let base = std::env::temp_dir().join(format!("quill-play-{}", std::process::id()));
        let mk = |n: &str, files: &[(&str, &str)]| {
            let d = base.join(n);
            std::fs::create_dir_all(&d).unwrap();
            for (f, body) in files {
                let p = d.join(f);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(p, body).unwrap();
            }
            d
        };
        let vite = mk("vite", &[("package.json", r#"{"scripts":{"dev":"vite"},"devDependencies":{"vite":"5"}}"#)]);
        let p = detect(&vite, "vite", None);
        assert_eq!((p.s.label.as_str(), p.s.port), ("Vite", Some(5173)));
        let bat = render_bat(&p);
        assert!(bat.contains("npm install --no-package-lock") && bat.contains("call npm run dev") && bat.contains(MARKER));
        let py = mk("py", &[("main.py", "import tkinter\n"), ("requirements.txt", "")]);
        assert_eq!(detect(&py, "py", None).s.label, "Python desktop app");
        let web = mk("web", &[("index.html", "<script type=\"module\" src=\"a.js\"></script>")]);
        assert_eq!(detect(&web, "web", None).s.action, "serve");
        let plain = mk("plain", &[("index.html", "<h1>hi</h1>")]);
        assert_eq!(detect(&plain, "plain", None).s.action, "open-file");
        let launcher = mk("launcher", &[("Start-App.bat", "@echo hi"), ("Stop-App.bat", "")]);
        let p = detect(&launcher, "launcher", None);
        assert_eq!((p.s.action.as_str(), p.s.stop_file.as_deref()), ("existing", Some("Stop-App.bat")));
        assert_eq!(detect(&mk("empty", &[("README.md", "")]), "empty", None).s.kind, "none");
        let _ = std::fs::remove_dir_all(&base);
    }
}

// ------------------------------------------------------------------ Check all projects

#[derive(Serialize, serde::Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub path: String,
    pub name: String,
    /// ok | fail | warn | skip
    pub status: String,
    pub label: String,
    pub detail: String,
    pub note: String,
    pub problem: String,
    pub output: Vec<String>,
    pub at: i64,
}

const CHECK_MAX: std::time::Duration = std::time::Duration::from_secs(180);

fn web_address(line: &str) -> Option<String> {
    for p in ["http://localhost:", "http://127.0.0.1:", "http://[::1]:"] {
        if let Some(i) = line.find(p) {
            let port: String = line[i + p.len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if !port.is_empty() {
                return Some(format!("http://localhost:{port}/"));
            }
        }
    }
    None
}

fn port_open(port: u16) -> bool {
    use std::net::{SocketAddr, TcpStream};
    let a: SocketAddr = ([127, 0, 0, 1], port).into();
    TcpStream::connect_timeout(&a, std::time::Duration::from_millis(250)).is_ok()
}

fn tail(lines: &[String], n: usize) -> Vec<String> {
    lines.iter().rev().take(n).rev().map(|l| l.chars().take(300).collect()).collect()
}

/// Try a project's Play in the background (desktop apps and console tools only
/// run their setup), stopping it again once it's clearly working.
pub fn check(dir: &Path, name: &str, custom: Option<serde_json::Value>, cancelled: &dyn Fn() -> bool) -> CheckResult {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::time::{Instant, SystemTime, UNIX_EPOCH};
    let interactive = custom.as_ref().and_then(|c| c["interactive"].as_bool()).unwrap_or(false);
    let custom2 = custom.clone();
    let p = detect(dir, name, custom);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let mut out = CheckResult { path: dir.to_string_lossy().into(), name: name.into(), label: p.s.label.clone(), detail: p.s.detail.clone(), at: now, ..Default::default() };
    let done = |mut o: CheckResult, status: &str, msg: &str, output: Vec<String>| {
        o.status = status.into();
        if status == "ok" || status == "skip" { o.note = msg.into() } else { o.problem = msg.into() }
        o.output = output;
        o
    };
    match p.s.action.as_str() {
        "none" => return done(out.clone(), "fail", &if p.s.detail.is_empty() { p.s.label.clone() } else { format!("{} ({})", p.s.label, p.s.detail) }, vec![]),
        "open-file" | "serve" => {
            let f = dir.join(p.file.clone().unwrap_or_default());
            return if f.exists() { done(out, "ok", "Web page found. It opens in your browser.", vec![]) } else { done(out, "fail", "The web page is missing.", vec![]) };
        }
        "extension" => return done(out, "ok", "Extension found. Load it from chrome://extensions.", vec![]),
        "exe" => {
            return if p.exe.as_ref().is_some_and(|e| e.exists()) { done(out, "ok", "Built program found. It wasn't started during the check.", vec![]) } else { done(out, "fail", "The built program is missing.", vec![]) };
        }
        "existing" => return done(out, "skip", "Uses your own launcher, so it wasn't test-run. Press Play to try it.", vec![]),
        _ => {}
    }
    if !cfg!(windows) {
        return done(out, "skip", "Checks run on Windows.", vec![]);
    }
    if let Err(e) = prepare(dir, name, custom2) {
        return done(out, "fail", &e, vec![]);
    }
    let dry = p.desktop || interactive;
    let mut cmd = Command::new("cmd.exe");
    cmd.args(["/d", "/c", BAT_NAME]).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).env("STREAMLINE", "1");
    if dry {
        cmd.env("STREAMLINE_DRY", "1");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return done(out, "fail", &e.to_string(), vec![]),
    };
    let pid = child.id();
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let last = std::sync::Arc::new(std::sync::Mutex::new(Instant::now()));
    let addr = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
    let mut readers = Vec::new();
    for stream in [child.stdout.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>), child.stderr.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>)].into_iter().flatten() {
        let (lines, last, addr) = (lines.clone(), last.clone(), addr.clone());
        readers.push(std::thread::spawn(move || {
            for l in BufReader::new(stream).lines().map_while(Result::ok) {
                let l: String = l.chars().filter(|c| !c.is_control() || *c == '\t').collect();
                if let Some(a) = web_address(&l) {
                    addr.lock().unwrap().get_or_insert(a);
                }
                lines.lock().unwrap().push(l);
                *last.lock().unwrap() = Instant::now();
            }
        }));
    }
    let began = Instant::now();
    let verdict: Result<i32, &str> = loop {
        if let Ok(Some(s)) = child.try_wait() {
            break Ok(s.code().unwrap_or(-1));
        }
        if cancelled() {
            break Err("cancelled");
        }
        if !dry {
            if addr.lock().unwrap().is_some() || p.s.port.is_some_and(port_open) {
                break Err("serving");
            }
            if began.elapsed().as_secs() > 15 && last.lock().unwrap().elapsed().as_secs() > 10 {
                break Err("quiet");
            }
        }
        if began.elapsed() > CHECK_MAX {
            break Err("timeout");
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
    };
    if verdict.is_err() {
        super::proc::kill_tree(pid);
        let _ = child.kill();
    }
    let _ = child.wait();
    for r in readers {
        let _ = r.join();
    }
    let all = lines.lock().unwrap().clone();
    out.output = tail(&all, 4);
    match verdict {
        Ok(0) => done(out, "ok", if dry { "Setup finished. Desktop apps and console tools aren't started during the check." } else { "Ran and finished successfully." }, tail(&all, 4)),
        Ok(code) => {
            let why = match code {
                9009 | 127 => "A program it needs isn't installed (or isn't on PATH).".to_string(),
                _ => format!("It stopped with an error (exit code {code})."),
            };
            done(out, "fail", &why, tail(&all, 25))
        }
        Err("serving") => {
            let a = addr.lock().unwrap().clone().or(p.s.port.map(|x| format!("http://localhost:{x}/"))).unwrap_or_default();
            done(out, "ok", &format!("Started and is serving {a}."), vec![])
        }
        Err("quiet") => done(out, "ok", "Started and kept running.", tail(&all, 4)),
        Err("cancelled") => done(out, "skip", "Cancelled.", vec![]),
        Err(_) => done(out, "warn", "Still setting up after 3 minutes, so the check stopped it.", tail(&all, 25)),
    }
}
