//! Why are my loans empty? Signs in and loads the account and loans pages exactly as the apps do,
//! then says at which step the loans go missing.
//!
//!   cargo run --example loans_check          (from `core/`; `SPYDUS_ORIGIN` for another library)
//!
//! It asks for the library ID and PIN in the terminal. The PIN isn't shown, saved or printed, and
//! only goes to the library, encrypted as in the apps. It reads pages and changes nothing. The
//! pages, which hold personal details, are saved under the git-ignored `.private/loans-check/`.

use std::error::Error;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::Command;

use librespydus_core::config;
use librespydus_core::fetch::{Http, is_sign_in_page, meta_refresh_url, normalize_brwenq_url};
use librespydus_core::parse::account::{has_unread_rows, parse_account_links, parse_patron_items};
use regex::Regex;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    if !std::io::stdin().is_terminal() {
        return Err("run this in a terminal: it asks for your library ID and PIN".into());
    }
    let origin = std::env::var("SPYDUS_ORIGIN").unwrap_or_else(|_| config::ORIGIN.to_owned());
    let http = Http::new(&origin)?;
    println!("Library: {}", http.origin());
    let id = ask("Library ID: ")?;
    let pin = ask_hidden("PIN (not shown): ")?;

    let session = http.login(id.trim(), &pin).await.map_err(|e| format!("1. Sign in: FAILED, {e}"))?;
    println!("1. Sign in: ok");

    let entry = http.fetch_authed(&format!("{}{}", http.origin(), config::LOGIN_RDT), &session).await?;
    save("1-entry.html", &entry)?;
    let Some(refresh) = meta_refresh_url(&entry) else {
        println!("2. Account page: FAILED, the library didn't accept the session it just gave");
        return Ok(());
    };
    let account = http.fetch_authed(&normalize_brwenq_url(&refresh), &session).await?;
    save("2-account.html", &account)?;
    let links = parse_account_links(&account, http.origin());
    println!(
        "2. Account page: {} bytes, sign-in page: {}; links found: loans {}, ready {}, pending {}, details {}",
        account.len(),
        is_sign_in_page(&account),
        links.loans_url.is_some(),
        links.reservations_ready_url.is_some(),
        links.reservations_pending_url.is_some(),
        links.personal_details_url.is_some(),
    );
    println!("   LOANRENQ links on the page: {}", account.matches("/LOANRENQ").count());
    let Some(loans_url) = links.loans_url else {
        println!("3. Loans page: not loaded, no loans link was recognised");
        return Ok(());
    };

    let loans = http.fetch_authed(&loans_url, &session).await?;
    save("3-loans.html", &loans)?;
    let list = parse_patron_items(&loans, http.origin());
    let checkboxes = Regex::new(r#"<input\b[^>]*\bname="SVL""#)?.find_iter(&loans).count();
    println!(
        "3. Loans page: {} bytes, sign-in page: {}; loans read: {}, header total: {:?}, row checkboxes: {checkboxes}, unread rows: {}",
        loans.len(),
        is_sign_in_page(&loans),
        list.items.len(),
        list.total,
        has_unread_rows(&loans, &list),
    );
    Ok(())
}

fn save(name: &str, html: &str) -> std::io::Result<()> {
    let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.private/loans-check"));
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(name), html)
}

fn ask(prompt: &str) -> std::io::Result<String> {
    print!("{prompt}");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

/// [`ask`] with the terminal's echo off. Refuses to ask if it can't be turned off.
fn ask_hidden(prompt: &str) -> Result<String, Box<dyn Error>> {
    if !Command::new("stty").arg("-echo").status()?.success() {
        return Err("couldn't hide the PIN in this terminal".into());
    }
    let answer = ask(prompt);
    let _ = Command::new("stty").arg("echo").status();
    println!();
    Ok(answer?)
}
