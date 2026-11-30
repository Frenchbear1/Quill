//! What each project has on GitHub besides its code: the website set on the
//! repository, its GitHub Pages address and its latest release.

use super::proc::gh;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Links {
    pub repo: String,
    pub homepage: String,
    pub pages: String,
    pub release: String,
    pub private: bool,
    pub description: String,
}

fn http(v: &serde_json::Value) -> String {
    v.as_str().filter(|s| s.starts_with("https://") || s.starts_with("http://")).unwrap_or("").to_string()
}

pub fn fetch(slugs: &[String]) -> Result<HashMap<String, Links>, String> {
    let ok = |s: &str| {
        let mut it = s.split('/');
        matches!((it.next(), it.next(), it.next()), (Some(o), Some(n), None)
            if !o.is_empty() && !n.is_empty() && o.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && n.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c)))
    };
    let list: Vec<&String> = slugs.iter().filter(|s| ok(s)).collect();
    let mut out = HashMap::new();
    let mut last_err = None;
    for batch in list.chunks(40) {
        let fields: Vec<String> = batch
            .iter()
            .enumerate()
            .map(|(n, slug)| {
                let (o, r) = slug.split_once('/').unwrap();
                format!(
                    "r{n}:repository(owner:{},name:{}){{homepageUrl url isPrivate description \
                     deployments(environments:[\"github-pages\"],first:1,orderBy:{{field:CREATED_AT,direction:DESC}}){{nodes{{latestStatus{{environmentUrl state}}}}}} \
                     latestRelease{{url}}}}",
                    serde_json::to_string(o).unwrap(),
                    serde_json::to_string(r).unwrap()
                )
            })
            .collect();
        let q = format!("query=query{{{}}}", fields.join(" "));
        let r = gh(&["api", "graphql", "-f", &q], 120, None);
        let v: serde_json::Value = match serde_json::from_str(&r.out) {
            Ok(v) => v,
            Err(_) => {
                last_err = Some(r.line());
                continue;
            }
        };
        for (n, slug) in batch.iter().enumerate() {
            let x = &v["data"][format!("r{n}")];
            if x.is_null() {
                continue;
            }
            let dep = &x["deployments"]["nodes"][0]["latestStatus"];
            out.insert(
                (*slug).clone(),
                Links {
                    repo: http(&x["url"]),
                    homepage: http(&x["homepageUrl"]),
                    pages: if dep["state"].as_str() == Some("INACTIVE") { String::new() } else { http(&dep["environmentUrl"]) },
                    release: http(&x["latestRelease"]["url"]),
                    private: x["isPrivate"].as_bool().unwrap_or(false),
                    description: x["description"].as_str().unwrap_or("").chars().take(300).collect(),
                },
            );
        }
    }
    if out.is_empty() {
        if let Some(e) = last_err {
            return Err(e);
        }
    }
    Ok(out)
}
