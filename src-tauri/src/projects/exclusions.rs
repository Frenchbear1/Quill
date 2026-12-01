//! Streamline's smart exclusions: large, regenerated, machine-specific or secret files
//! never get uploaded or zipped.

struct Rule {
    re: Glob,
    dir: bool,
    multi: bool,
}

const DEFAULTS: &[(&str, bool)] = &[
    ("node_modules", true), ("build", true), ("dist", true), ("out", true), ("target", true), (".next", true),
    (".nuxt", true), (".svelte-kit", true), (".parcel-cache", true), (".turbo", true), (".cache", true), (".expo", true),
    ("coverage", true), ("__pycache__", true), (".pytest_cache", true), (".mypy_cache", true), (".venv", true),
    ("venv", true), (".gradle", true), (".idea", true), (".vs", true), ("obj", true), ("**/bin/Debug", true),
    ("**/bin/Release", true), ("Pods", true), ("DerivedData", true), (".terraform", true),
    ("Streamline-Play.bat", false), (".DS_Store", false), ("Thumbs.db", false), ("desktop.ini", false), ("*.log", false),
    ("*.tmp", false), ("*.swp", false), ("*.pyc", false), (".env", false), (".env.*", false), ("*.pem", false),
    ("*.key", false), ("*.pfx", false), ("*.p12", false),
];

/// A tiny case-insensitive glob: `*` (no slash), `**/` (any depth), `?`.
struct Glob(Vec<Tok>);
#[derive(Clone)]
enum Tok {
    Lit(char),
    Star,
    AnyDirs,
    One,
}

impl Glob {
    fn new(g: &str) -> Glob {
        let c: Vec<char> = g.chars().collect();
        let mut v = Vec::new();
        let mut i = 0;
        while i < c.len() {
            match c[i] {
                '*' if c.get(i + 1) == Some(&'*') && c.get(i + 2) == Some(&'/') => {
                    v.push(Tok::AnyDirs);
                    i += 3;
                }
                '*' if c.get(i + 1) == Some(&'*') => {
                    v.push(Tok::AnyDirs);
                    i += 2;
                }
                '*' => {
                    v.push(Tok::Star);
                    i += 1;
                }
                '?' => {
                    v.push(Tok::One);
                    i += 1;
                }
                ch => {
                    v.push(Tok::Lit(ch.to_ascii_lowercase()));
                    i += 1;
                }
            }
        }
        Glob(v)
    }

    fn is_match(&self, s: &str) -> bool {
        let s: Vec<char> = s.chars().map(|c| c.to_ascii_lowercase()).collect();
        fn go(p: &[Tok], s: &[char]) -> bool {
            match p.first() {
                None => s.is_empty(),
                Some(Tok::Lit(c)) => s.first() == Some(c) && go(&p[1..], &s[1..]),
                Some(Tok::One) => s.first().is_some_and(|c| *c != '/') && go(&p[1..], &s[1..]),
                Some(Tok::Star) => (0..=s.len()).take_while(|&i| i == 0 || s[i - 1] != '/').any(|i| go(&p[1..], &s[i..])),
                Some(Tok::AnyDirs) => (0..=s.len()).filter(|&i| i == 0 || s[i - 1] == '/').any(|i| go(&p[1..], &s[i..])),
            }
        }
        go(&self.0, &s)
    }
}

fn compile(raw: &str, force_dir: bool) -> Option<Rule> {
    let mut g = raw.trim().replace('\\', "/");
    if g.is_empty() || g.starts_with('#') {
        return None;
    }
    let mut dir = force_dir;
    if g.ends_with('/') {
        dir = true;
        g.pop();
    }
    let mut multi = false;
    if let Some(rest) = g.strip_prefix('/') {
        multi = true;
        g = rest.to_string();
    }
    if g.contains('/') {
        multi = true;
    }
    (!g.is_empty()).then(|| Rule { re: Glob::new(&g), dir, multi })
}

pub struct Matcher(Vec<Rule>);

impl Matcher {
    pub fn new(extra: &[String]) -> Matcher {
        let mut rules: Vec<Rule> = DEFAULTS.iter().filter_map(|(g, d)| compile(g, *d)).collect();
        rules.extend(extra.iter().filter_map(|g| compile(g, false)));
        Matcher(rules)
    }

    /// `rel` uses forward slashes, relative to the folder being uploaded.
    pub fn excluded(&self, rel: &str, is_dir: bool) -> bool {
        let segs: Vec<&str> = rel.split('/').collect();
        if segs.iter().any(|s| s.eq_ignore_ascii_case(".git")) {
            return true;
        }
        for i in 0..segs.len() {
            let seg_dir = i < segs.len() - 1 || is_dir;
            for r in &self.0 {
                if r.dir && !seg_dir {
                    continue;
                }
                let subject = if r.multi { segs[..=i].join("/") } else { segs[i].to_string() };
                if r.re.is_match(&subject) {
                    let low = segs[i].to_lowercase();
                    if !seg_dir && [".env.example", ".env.sample", ".env.template", ".env.dist"].contains(&low.as_str()) {
                        continue;
                    }
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn excludes_like_streamline() {
        let m = super::Matcher::new(&["secret-notes/".into()]);
        assert!(m.excluded("node_modules", true));
        assert!(m.excluded("web/node_modules/x.js", false));
        assert!(m.excluded(".env", false));
        assert!(m.excluded(".env.local", false));
        assert!(!m.excluded(".env.example", false));
        assert!(m.excluded("src/app/bin/Debug/a.dll", false));
        assert!(!m.excluded("src/bin/tool.rs", false));
        assert!(m.excluded("debug.LOG", false));
        assert!(!m.excluded("build.rs", false));
        assert!(m.excluded("secret-notes", true));
        assert!(!m.excluded("src/main.rs", false));
    }
}
