//! GitHub sign-in through the GitHub CLI. Tokens are never read or returned.
//! Several accounts can be signed in at once; one is active (used by default).

use super::proc::{gh, Out};
use serde::Serialize;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub user: String,
    pub active: bool,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub gh_found: bool,
    pub signed_in: bool,
    pub user: Option<String>,
    pub accounts: Vec<Account>,
}

pub fn parse(r: &Out) -> AuthStatus {
    let text = format!("{}\n{}", r.out, r.err);
    if r.code == -1 && text.contains("Could not find") {
        return AuthStatus::default();
    }
    let mut accounts: Vec<Account> = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if let Some(i) = l.find(" account ") {
            if l.contains("Logged in to") || l.contains("Failed to log in") {
                let rest = &l[i + 9..];
                let user = rest.split_whitespace().next().unwrap_or("").trim_matches(|c| c == '(' || c == ')').to_string();
                if !user.is_empty() && l.contains("Logged in to") {
                    accounts.push(Account { user, active: false });
                }
            }
        } else if l.starts_with("- Active account:") || l.starts_with("Active account:") {
            if let Some(a) = accounts.last_mut() {
                a.active = l.ends_with("true");
            }
        } else if let Some(rest) = l.strip_prefix("✓ Logged in to github.com as ") {
            // older gh: one account, "as NAME (keyring)"
            let user = rest.split_whitespace().next().unwrap_or("").to_string();
            if !user.is_empty() {
                accounts.push(Account { user, active: true });
            }
        }
    }
    if accounts.len() == 1 {
        accounts[0].active = true;
    }
    let user = accounts.iter().find(|a| a.active).map(|a| a.user.clone());
    AuthStatus { gh_found: true, signed_in: user.is_some(), user, accounts }
}

pub fn status() -> AuthStatus {
    parse(&gh(&["auth", "status", "--hostname", "github.com"], 20, None))
}

fn after(r: Out) -> Result<AuthStatus, String> {
    if !r.ok() {
        return Err(r.line());
    }
    // Let git use whichever account is active now.
    let _ = gh(&["auth", "setup-git", "--hostname", "github.com"], 20, None);
    Ok(status())
}

pub fn switch(user: &str) -> Result<AuthStatus, String> {
    after(gh(&["auth", "switch", "--hostname", "github.com", "--user", user], 20, None))
}

pub fn logout(user: &str) -> Result<AuthStatus, String> {
    let r = gh(&["auth", "logout", "--hostname", "github.com", "--user", user], 20, None);
    if !r.ok() {
        return Err(r.line());
    }
    Ok(status())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_several_accounts() {
        let r = Out {
            code: 0,
            out: String::new(),
            err: "github.com\n  ✓ Logged in to github.com account Frenchbear1 (keyring)\n  - Active account: true\n  - Git operations protocol: https\n  ✓ Logged in to github.com account labarre-work (keyring)\n  - Active account: false\n".into(),
        };
        let s = parse(&r);
        assert!(s.signed_in);
        assert_eq!(s.user.as_deref(), Some("Frenchbear1"));
        assert_eq!(s.accounts.len(), 2);
        assert!(!s.accounts[1].active);
    }

    #[test]
    fn signed_out() {
        let r = Out { code: 1, out: String::new(), err: "You are not logged into any GitHub hosts. To log in, run: gh auth login".into() };
        let s = parse(&r);
        assert!(s.gh_found && !s.signed_in && s.accounts.is_empty());
    }
}
