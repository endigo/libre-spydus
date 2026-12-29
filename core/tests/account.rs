//! `parse::account` — golden parity with `middleware/src/parse/account.ts` (rows from
//! `tests/golden/MANIFEST.md`) plus edge cases whose expected JSON was produced by running the
//! TS parser (Bun HTMLRewriter) on the same HTML.
//!
//! Private rows hold the user's real account data: they skip when absent and never print values.

mod common;

use librespydus_core::config::ORIGIN;
use librespydus_core::parse::account::{parse_account_links, parse_patron_items, parse_personal_details};
use librespydus_core::types::PersonalDetails;

// ---- synthetic goldens ----

#[test]
fn golden_synthetic_account_links() {
    let html = common::fixture("synthetic/account-links.html");
    common::assert_golden(
        &parse_account_links(&html, ORIGIN),
        "synthetic/account-links.json",
    );
}

#[test]
fn golden_synthetic_patron_items() {
    let html = common::fixture("synthetic/patron-items.html");
    common::assert_golden(
        &parse_patron_items(&html, ORIGIN),
        "synthetic/patron-items.json",
    );
}

#[test]
fn golden_synthetic_personal_details() {
    let html = common::fixture("synthetic/personal-details.html");
    common::assert_golden(&parse_personal_details(&html), "synthetic/personal-details.json");
}

#[test]
fn personal_details_take_the_card_rows_only() {
    let row = |label: &str, value: &str| {
        format!(r#"<div class="row"><div class="col-sm-3 fd-caption"><span>{label}</span><span>:</span></div><div class="col"><span class="d-block">{value}</span></div></div>"#)
    };
    // Other libraries' labels; the first matching row wins; entities are decoded.
    let html = [row("Barcode", "21234&#48;00567890"), row("Card number", "IGNORED"), row("Expiry date", "1 Jan 2030")].concat();
    assert_eq!(
        parse_personal_details(&html),
        PersonalDetails { card_number: Some("21234000567890".into()), card_expires: Some("1 Jan 2030".into()) }
    );
    // No card rows, an empty value, or not a details page at all.
    assert_eq!(parse_personal_details(&row("Username", "tborrower")), PersonalDetails::default());
    assert_eq!(parse_personal_details(&row("Card number", " ")), PersonalDetails::default());
    assert_eq!(parse_personal_details("<html>Please log in</html>"), PersonalDetails::default());
}

// ---- private goldens (skip when the staged account data is absent) ----

#[test]
fn golden_private_account_links() {
    if common::skip_private("golden_private_account_links") {
        return;
    }
    let html = common::fixture("private/account-details-opac.html");
    common::assert_golden(
        &parse_account_links(&html, ORIGIN),
        "private/account-links.json",
    );
}

fn private_patron(name: &str) {
    if common::skip_private(name) {
        return;
    }
    let html = common::fixture(&format!("private/{name}.html"));
    common::assert_golden(
        &parse_patron_items(&html, ORIGIN),
        &format!("private/{name}.json"),
    );
}

#[test]
fn golden_private_loans_1() {
    private_patron("loans-1");
}

#[test]
fn golden_private_reservations_2() {
    private_patron("reservations-2");
}

#[test]
fn golden_private_reservations_5() {
    private_patron("reservations-5");
}

// ---- edge cases vs TS output ----

fn check(cases: &[(&str, &str, &str)], parse: impl Fn(&str) -> serde_json::Value) {
    for (name, html, expected) in cases {
        let expected: serde_json::Value = serde_json::from_str(expected).unwrap();
        assert_eq!(parse(html), expected, "case {name}");
    }
}

/// Header rows and rows without irn/title are dropped; first truthy SVL wins; last cover wins
/// (a placeholder-only img doesn't clear it); fields ignore a blank caption and overwrite
/// duplicates; actions are double-decoded, absolutized, deduped by href, and need a label;
/// only direct `span.d-block` children of `div.card-text` are lines; a nested `<tr>` clears
/// `current` (TS quirk), so the outer row loses its title; an implicitly closed `<tr>` still
/// runs its end handler at the enclosing close (rows come out inner-first); `total` falls back
/// to the item count and is null for a comma-only "of ,,".
#[test]
fn patron_items_edge_cases_match_ts() {
    check(PATRON_CASES, |html| {
        serde_json::to_value(parse_patron_items(html, ORIGIN)).unwrap()
    });
}

/// The loans page since December 2026 (Canning): `h2` titles in `span`s, and a loan whose title
/// has no link. Same markup as the live page, made-up loans.
#[test]
fn loans_with_h2_titles_are_read_with_or_without_a_link() {
    let row = |irn: &str, title: &str, due: &str| {
        let renew = format!(r#"<a class="dropdown-item" href="/cgi-bin/spydus.exe/PGM/OPAC/CCOPT/1/0/N/3/LOANRENQ?SVL={irn}&amp;SETDESC=Current%20loans">Renew loan</a>"#);
        format!(
            r#"<tr><td class="counter counter-select"><input class="form-check-input" type="checkbox" name="SVL" id="selCheck1" value="{irn}" /><div class="dropdown-menu">{renew}</div></td><td class="col-image"><img class="imgsc" data-imgurls="https://secure.syndetics.com/index.aspx?isbn=9780000000002/mc.gif&amp;client=x**" /></td><td><h2 class="card-title mb-0"><span class="d-block">{title}</span></h2><div class="card-text"><span class="d-block">Author, Ann</span><span class="d-block">2019</span></div></td><td data-caption="Due"><span class="d-block">{due}</span></td><td data-caption="Status"><span class="d-block"><span class="loan-due-soon">Due soon</span></span></td><td><div class="dropdown-menu">{renew}</div></td></tr>"#
        )
    };
    let html = format!(
        r#"<table><thead><tr><th><input type="checkbox" id="selAllCheck" /></th><th>Details</th></tr></thead><tbody>{}{}</tbody></table>"#,
        row("101", "<span>No page [MOST WANTED]</span>", "31 Dec 2026"),
        row("102", r#"<a href="/cgi-bin/spydus.exe/ENQ/OPAC/BIBENQ/1?SETLVL=&amp;QRY=IRN(42)&amp;NAVLVL=SET"><span>Linked book</span></a>"#, "10 Jan 2027"),
    );
    let list = parse_patron_items(&html, ORIGIN);
    assert_eq!(list.total, Some(2));
    let [plain, linked] = &list.items[..] else { panic!("{list:?}") };
    assert_eq!((plain.irn.as_deref(), plain.title.as_deref()), (Some("101"), Some("No page [MOST WANTED]")));
    assert_eq!((&plain.bib_url, &plain.bib_irn), (&None, &None));
    assert_eq!((linked.title.as_deref(), linked.bib_irn.as_deref()), (Some("Linked book"), Some("42")));
    for (item, due) in [(plain, "31 Dec 2026"), (linked, "10 Jan 2027")] {
        assert_eq!((item.author.as_deref(), item.year.as_deref()), (Some("Author, Ann"), Some("2019")));
        assert_eq!(item.fields.get("Due").map(String::as_str), Some(due));
        assert_eq!(item.actions.len(), 1, "the row's two menus are one Renew");
    }
}

/// First matching link wins per kind; FMT is case-sensitive; non-OPAC links are ignored; the name
/// buffer resets on every matching element (last one wins) and an all-blank name is null.
#[test]
fn account_links_edge_cases_match_ts() {
    check(LINK_CASES, |html| {
        let mut links = serde_json::to_value(parse_account_links(html, ORIGIN)).unwrap();
        // Not in the TS parser (added for My card); the synthetic golden covers it.
        links.as_object_mut().unwrap().remove("personalDetailsUrl");
        links
    });
}

/// (case, html, expected TS JSON) for `parse_patron_items`, generated by running the TS parser.
const PATRON_CASES: &[(&str, &str, &str)] = &[
    (
        "rows_filtering",
        r#"<table><tr><th>Title</th></tr><tr><td><input name="SVL" value=""><input name="SVL" value="7"><input name="SVL" value="8"></td><td><h3 class="card-title"><a href="/b?QRY=IRN(42)">Kept</a></h3></td></tr><tr><td><input name="SVL" value="9"><h3 class="card-title"><a href="/b">  </a></h3></td></tr><tr><td><h3 class="card-title"><a href="/b">No irn</a></h3></td></tr></table>"#,
        r#"{"total": 1, "items": [{"irn": "7", "bibIrn": "42", "title": "Kept", "bibUrl": "https://canning.spydus.com/b?QRY=IRN(42)", "author": null, "year": null, "coverUrls": [], "isbn": null, "fields": {}, "actions": []}]}"#,
    ),
    (
        "covers_last_wins",
        r#"<table><tr><td><input name="SVL" value="1"><img class="imgsc" data-imgurls="https://a/1.jpg?isbn=1111111111"><img class="imgsc" data-imgurls="https://a/2.jpg"><img class="imgsc" data-imgurls="https://secure.syndetics.com/index.aspx?isbn=/mc.gif"><h3 class="card-title"><a href="/b?IRN=5">T</a></h3></td></tr></table>"#,
        r#"{"total": 1, "items": [{"irn": "1", "bibIrn": "5", "title": "T", "bibUrl": "https://canning.spydus.com/b?IRN=5", "author": null, "year": null, "coverUrls": ["https://a/2.jpg"], "isbn": "1111111111", "fields": {}, "actions": []}]}"#,
    ),
    (
        "actions_and_fields",
        r#"<table><tr><td><input name="SVL" value="1"><h3 class="card-title"><a href="/b">T</a></h3></td><td data-caption="">blank caption</td><td data-caption="Due">1 Jan</td><td data-caption="Due"> 2   Jan </td><td><a class="dropdown-item" href="">No href</a><a class="dropdown-item" href="/r?A=1&amp;amp;B=2">Renew</a><a class="dropdown-item" href="https://canning.spydus.com/r?A=1&amp;B=2">Renew again</a><a class="dropdown-item" href="/x">   </a><a class="dropdown-item" href="/y">Y <b>bold</b></a></td></tr></table>"#,
        r#"{"total": 1, "items": [{"irn": "1", "bibIrn": null, "title": "T", "bibUrl": "https://canning.spydus.com/b", "author": null, "year": null, "coverUrls": [], "isbn": null, "fields": {"Due": "2 Jan"}, "actions": [{"label": "Renew", "href": "https://canning.spydus.com/r?A=1&B=2"}, {"label": "Y bold", "href": "https://canning.spydus.com/y"}]}]}"#,
    ),
    (
        "lines_author_year",
        r#"<table><tr><td><input name="SVL" value="1"><h3 class="card-title"><a href="/b">T</a></h3><div class="card-text"><span class="d-block"> </span><span class="d-block">2019 – 2020</span><span class="d-block">Smith, Jo</span><span class="d-block">Other</span><div><span class="d-block">not a direct child</span></div></div></td></tr></table>"#,
        r#"{"total": 1, "items": [{"irn": "1", "bibIrn": null, "title": "T", "bibUrl": "https://canning.spydus.com/b", "author": "Smith, Jo", "year": "2019 – 2020", "coverUrls": [], "isbn": null, "fields": {}, "actions": []}]}"#,
    ),
    (
        "nested_tr",
        r#"<table><tr><td><input name="SVL" value="1"><table><tr><td>inner</td></tr></table><h3 class="card-title"><a href="/b">Outer after inner</a></h3></td></tr></table>"#,
        r#"{"total": 0, "items": []}"#,
    ),
    (
        "implicit_tr_close",
        r#"<table><tr><td><input name="SVL" value="1"><h3 class="card-title"><a href="/b">First</a></h3><tr><td><input name="SVL" value="2"><h3 class="card-title"><a href="/b">Second</a></h3></td></tr></table>"#,
        r#"{"total": 2, "items": [{"irn": "2", "bibIrn": null, "title": "Second", "bibUrl": "https://canning.spydus.com/b", "author": null, "year": null, "coverUrls": [], "isbn": null, "fields": {}, "actions": []}, {"irn": "1", "bibIrn": null, "title": "First", "bibUrl": "https://canning.spydus.com/b", "author": null, "year": null, "coverUrls": [], "isbn": null, "fields": {}, "actions": []}]}"#,
    ),
    (
        "total_none",
        r#"<p>nothing</p>"#,
        r#"{"total": 0, "items": []}"#,
    ),
    (
        "total_commas_only",
        r#"<div class="result-header-brief">Showing of ,,</div>"#,
        r#"{"total": null, "items": []}"#,
    ),
    (
        "total_header",
        r#"<div class="result-header-brief">Showing 1 - 2 OF
 1,234</div>"#,
        r#"{"total": 1234, "items": []}"#,
    ),
];

/// (case, html, expected TS JSON) for `parse_account_links`.
const LINK_CASES: &[(&str, &str, &str)] = &[
    (
        "links_first_wins",
        r#"<nav class="navbar"><span class="dropdown-toggle-account">First Name</span></nav><span class="account-name"> Last  &amp; Final </span><a href="/cgi-bin/spydus.exe/ENQ/OPAC/LOANRENQ/1?FMT=cl">lower fmt</a><a href="/cgi-bin/spydus.exe/ENQ/OPAC/LOANRENQ/2?A=1&amp;FMT=CL">loans</a><a href="/cgi-bin/spydus.exe/ENQ/OPAC/LOANRENQ/3?FMT=CL">loans 2</a><a href="/cgi-bin/spydus.exe/ENQ/WPAC/RSVCENQ/4?FMT=AR">wpac</a><a href="/cgi-bin/spydus.exe/ENQ/OPAC/RSVCENQ/5?FMT=WR">pending</a>"#,
        r#"{"name": "Last & Final", "loansUrl": "https://canning.spydus.com/cgi-bin/spydus.exe/ENQ/OPAC/LOANRENQ/2?A=1&FMT=CL", "reservationsReadyUrl": null, "reservationsPendingUrl": "https://canning.spydus.com/cgi-bin/spydus.exe/ENQ/OPAC/RSVCENQ/5?FMT=WR"}"#,
    ),
    (
        "links_empty_name",
        r#"<div id="accountDropdown">   </div>"#,
        r#"{"name": null, "loansUrl": null, "reservationsReadyUrl": null, "reservationsPendingUrl": null}"#,
    ),
    (
        // Current Spydus template (Canning, 2026-10-12): the signed-in navbar link carries the name.
        "links_navbar_login_menu_name",
        r##"<li class="brw-loggedin nav-item dropup dropdown-lg"><a class="nav-link dropdown-toggle pseudo-icon-after" href="#" id="navbarLoginMenuLinkName" role="button">Ada  Lovelace</a></li>"##,
        r#"{"name": "Ada Lovelace", "loansUrl": null, "reservationsReadyUrl": null, "reservationsPendingUrl": null}"#,
    ),
    (
        "links_none",
        r#"<p>guest</p>"#,
        r#"{"name": null, "loansUrl": null, "reservationsReadyUrl": null, "reservationsPendingUrl": null}"#,
    ),
];

#[test]
fn golden_private_personal_details() {
    if common::skip_private("golden_private_personal_details") {
        return;
    }
    let html = common::fixture("private/personal-details.html");
    common::assert_golden(&parse_personal_details(&html), "private/personal-details.json");
}
