//! Builds the MapCraft website: copies `site/`, then renders the tutorial in `docs/tutorial/`, the
//! guide in `docs/guide/`, the developer docs in `docs/`, `godot/README.md` and the changelog from
//! `patchnotes/`.
//!
//! `cargo run --manifest-path site/gen/Cargo.toml -- [--out DIR] [--sync]`
//! writes to `target/site` by default; `--sync` also rewrites the shortcut lists in
//! `docs/guide/shortcuts.md` from the code.
//!
//! Each section's `README.md` is its index page; its `##` headings group the sidebar and its link
//! order sets the page order. Pages are split into blocks at `##` and `###` headings, and a
//! paragraph holding only images becomes the block's screenshots, shown beside its text
//! (`img/x.webp#wide` spans the block instead).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};

type Result<T> = std::result::Result<T, String>;

const DEFAULT_REPO: &str = "https://github.com/bearlikelion/MapCraft";
/// Patch notes link the guide by its full address, so they also work as the release's text on GitHub.
const SITE: &str = "https://mapcraft.site/";
const SECTIONS: [&str; 3] = ["Tutorial", "User Guide", "For developers"];
/// Folders whose `img/` is copied beside their pages.
const IMAGES: [(&str, &str); 3] = [("docs/tutorial", "tutorial"), ("docs/guide", "guide"), ("docs", "technical")];
const SHORTCUTS: &str = "docs/guide/shortcuts.md";
/// The header's search box; `search.js` fills its results from `search-index.js`.
const SEARCH: &str = r#"<div class="search" role="search"><input type="search" placeholder="Search the docs" aria-label="Search the docs" autocomplete="off" spellcheck="false"><kbd aria-hidden="true">/</kbd><div class="search-results" role="listbox" hidden></div></div>"#;
const FONTS: &str = "https://fonts.googleapis.com/css2?family=Public+Sans:ital,wght@0,400..900;1,400&family=JetBrains+Mono:wght@400..600&display=swap";

struct Page {
    /// A sidebar link to another section's front page, which is rendered with its own section.
    link_only: bool,
    /// Repository path of the Markdown source.
    src: String,
    /// Site path of the generated page.
    out: String,
    title: String,
    section: &'static str,
    /// The sidebar group, from the section index's `##` headings.
    group: String,
    text: String,
}

struct Heading {
    id: String,
    text: String,
}

struct Ctx<'a> {
    root: &'a Path,
    pages: &'a [Page],
    repo: &'a str,
}

fn main() {
    if let Err(e) = run() {
        eprintln!("site: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().map_err(|e| format!("{}: {e}", root.display()))?;
    let mut out = root.join("target/site");
    let mut sync = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--out" => out = PathBuf::from(args.next().ok_or("--out needs a folder")?),
            "--sync" => sync = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let index = read(&root.join("site/index.html"))?;
    let repo = attr(&index, "data-repo").unwrap_or(DEFAULT_REPO).trim_end_matches('/').to_string();

    let mut pages = collect(&root)?;
    let (lists, more) = shortcut_lists(&root)?;
    for p in pages.iter_mut().filter(|p| p.src == SHORTCUTS) {
        if let Some(text) = splice(&p.text, "shortcuts", &lists).and_then(|t| splice(&t, "shortcuts-more", &more)) {
            if sync && text != p.text {
                write(&root.join(&p.src), &text)?;
            }
            p.text = text;
        }
    }

    copy_dir(&root.join("site"), &out, &["gen"])?;
    for (from, to) in IMAGES {
        let dir = root.join(from).join("img");
        if dir.is_dir() {
            copy_dir(&dir, &out.join(to).join("img"), &[])?;
        }
    }
    let ctx = Ctx { root: &root, pages: &pages, repo: &repo };
    for p in pages.iter().filter(|p| !p.link_only) {
        write(&out.join(&p.out), &render(p, &ctx))?;
    }
    write(&out.join("search-index.js"), &search_index(&pages))?;
    write(&out.join("changelog/index.html"), &changelog(&releases(&root)?, &ctx))?;
    let shown = pages.iter().filter(|p| !p.link_only).map(|p| p.out.as_str());
    let urls: String = ["index.html", "changelog/index.html"].into_iter().chain(shown).map(|o| format!("<url><loc>{}</loc></url>\n", address(o))).collect();
    write(&out.join("sitemap.xml"), &format!("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n{urls}</urlset>\n"))?;
    println!("site: {} pages in {}", pages.iter().filter(|p| !p.link_only).count(), out.display());
    Ok(())
}

/// Every page in sidebar order: the tutorial, the guide, then the developer docs.
fn collect(root: &Path) -> Result<Vec<Page>> {
    let guide = md_files(&root.join("docs/guide"))?.into_iter().map(|n| format!("docs/guide/{n}")).collect();
    let mut technical: Vec<String> = md_files(&root.join("docs"))?.into_iter().map(|n| format!("docs/{n}")).collect();
    technical.push("godot/README.md".into());
    let mut pages = section(root, "Tutorial", "docs/tutorial/README.md", "tutorial", Vec::new())?;
    pages.extend(section(root, "User Guide", "docs/guide/README.md", "guide", guide)?);
    pages.extend(section(root, "For developers", "docs/README.md", "technical", technical)?);
    // A section index that links another section's front page under one of its groups lists it there too.
    let fronts: Vec<(String, String, String)> =
        pages.iter().filter(|p| p.out.ends_with("/index.html") && !p.link_only).map(|p| (p.src.clone(), p.out.clone(), p.title.clone())).collect();
    for p in pages.iter_mut().filter(|p| p.link_only) {
        if let Some((_, out, _)) = fronts.iter().find(|(src, _, _)| *src == p.src) {
            p.out.clone_from(out);
        }
    }
    pages.retain(|p| !p.link_only || p.out.ends_with("/index.html"));
    Ok(pages)
}

/// A section's index page, then its other pages in the order the index links them, each in the
/// group of the `##` heading it is linked under; unlinked pages come last under More.
fn section(root: &Path, name: &'static str, index: &str, dir: &str, srcs: Vec<String>) -> Result<Vec<Page>> {
    let text = read(&root.join(index))?;
    let base = index.rsplit_once('/').map_or("", |(d, _)| d);
    let mut order: Vec<(String, String)> = Vec::new();
    let mut group = String::new();
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            group = h.trim().to_string();
            continue;
        }
        // Only the grouped lists set the order; links in the intro text do not.
        if group.is_empty() {
            continue;
        }
        for l in links(line) {
            let path = l.split('#').next().unwrap_or_default();
            if let Some(src) = normalize(&format!("{base}/{path}")).filter(|s| !order.iter().any(|(o, _)| o == s)) {
                order.push((src, group.clone()));
            }
        }
    }
    let mut rest = Vec::new();
    for src in srcs.into_iter().filter(|s| s != index) {
        let at = order.iter().position(|(s, _)| *s == src);
        let group = at.and_then(|i| order.get(i)).map_or_else(|| "More".to_string(), |(_, g)| g.clone());
        let file = match stem(&src) {
            "README" => src.rsplit('/').nth(1).unwrap_or("readme"),
            s => s,
        };
        let text = read(&root.join(&src))?;
        rest.push((at.unwrap_or(usize::MAX), page(src.clone(), format!("{dir}/{file}.html"), name, group, text)));
    }
    for (at, (src, group)) in order.iter().enumerate() {
        let other = src.ends_with("README.md") && src != index && !rest.iter().any(|(_, p): &(usize, Page)| p.src == *src);
        if other && root.join(src).is_file() {
            let mut link = page(src.clone(), String::new(), name, group.clone(), read(&root.join(src))?);
            link.link_only = true;
            rest.push((at, link));
        }
    }
    rest.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase())));
    let mut pages = vec![page(index.to_string(), format!("{dir}/index.html"), name, String::new(), text)];
    pages.extend(rest.into_iter().map(|(_, p)| p));
    Ok(pages)
}

fn page(src: String, out: String, section: &'static str, group: String, text: String) -> Page {
    let title = text.lines().find_map(|l| l.strip_prefix("# ")).map_or_else(|| stem(&src).to_string(), |t| t.replace('`', ""));
    Page { link_only: false, src, out, title, section, group, text }
}

fn render(p: &Page, ctx: &Ctx) -> String {
    let (body, heads) = markdown(&p.text, p, ctx, true);
    let mut toc = String::new();
    if heads.len() > 1 {
        toc.push_str("<ul class=\"toc\">\n");
        for h in &heads {
            let _ = writeln!(toc, "<li><a href=\"#{}\">{}</a></li>", h.id, esc(&h.text));
        }
        toc.push_str("</ul>\n");
    }
    layout(p, ctx, &body, "", &toc)
}

struct Release {
    version: String,
    /// The tag's date as `YYYY-MM-DD`; `None` before the release is tagged.
    date: Option<String>,
    text: String,
}

/// Every `patchnotes/*.md`, newest version first, dated by its tag.
fn releases(root: &Path) -> Result<Vec<Release>> {
    let dir = root.join("patchnotes");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let tags = tag_dates(root);
    let mut out = Vec::new();
    for name in md_files(&dir)? {
        let version = stem(&name).to_string();
        let date = tags.iter().find(|(t, _)| *t == version).map(|(_, d)| d.clone());
        out.push(Release { text: read(&dir.join(&name))?, version, date });
    }
    out.sort_by_key(|r| std::cmp::Reverse(version_key(&r.version)));
    Ok(out)
}

fn version_key(v: &str) -> Vec<u64> {
    v.trim_start_matches('v').split(['.', '-']).map(|p| p.parse().unwrap_or(0)).collect()
}

/// (tag, `YYYY-MM-DD`) for every tag; empty when git or the tags are missing.
fn tag_dates(root: &Path) -> Vec<(String, String)> {
    let Ok(out) =
        std::process::Command::new("git").arg("-C").arg(root).args(["for-each-ref", "refs/tags", "--format=%(refname:short) %(creatordate:short)"]).output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.split_once(' ').map(|(t, d)| (t.to_string(), d.to_string()))).collect()
}

/// `2026-11-06` as `Nov 6, 2026`, or `Nov 6` without the year.
fn short_date(iso: &str, year: bool) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut parts = iso.split('-');
    let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next()) else { return iso.to_string() };
    let month = m.parse::<usize>().ok().and_then(|m| MONTHS.get(m.wrapping_sub(1)));
    match (month, d.parse::<u32>()) {
        (Some(m), Ok(d)) if year => format!("{m} {d}, {y}"),
        (Some(m), Ok(d)) => format!("{m} {d}"),
        _ => iso.to_string(),
    }
}

/// The changelog page: each release with its `##` headings as groups, older ones folded, and the releases in the sidebar.
fn changelog(releases: &[Release], ctx: &Ctx) -> String {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_GFM;
    let mut body = String::from(
        "<section class=\"intro l1\">\n<h1 id=\"changelog\">Changelog</h1>\n<label class=\"only-new\"><input type=\"checkbox\" id=\"only-new\">New features only</label>\n</section>\n",
    );
    let mut nav = String::from("<div class=\"side-section changelog\">\n<p class=\"side-title\">Versions</p>\n<ul>\n");
    let latest = releases.iter().position(|r| r.date.is_some());
    for (i, r) in releases.iter().enumerate() {
        let id = esc(&r.version);
        let number = esc(r.version.trim_start_matches('v'));
        // A version that never got its own tag came out with the next one that did.
        let with = releases.iter().take(i).rev().find(|n| n.date.is_some()).map(|n| n.version.trim_start_matches('v'));
        let (short, long) = match (r.date.as_deref(), with) {
            (Some(d), _) => (short_date(d, false), format!("<time datetime=\"{}\">{}</time>", esc(d), short_date(d, true))),
            (None, Some(v)) => (format!("in {}", esc(v)), format!("Released with {}", esc(v))),
            (None, None) => ("Not out yet".to_string(), "Not out yet".to_string()),
        };
        let _ = writeln!(nav, "<li><a href=\"#{id}\"><span>{number}</span><small>{short}</small></a></li>");
        let mut groups: Vec<(&str, String)> = Vec::new();
        for line in r.text.lines().filter(|l| !l.starts_with("# ")) {
            if let Some(h) = line.strip_prefix("## ") {
                groups.push((h.trim(), String::new()));
                continue;
            }
            if groups.is_empty() {
                groups.push(("", String::new()));
            }
            if let Some((_, text)) = groups.last_mut() {
                text.push_str(line);
                text.push('\n');
            }
        }
        groups.retain(|(_, text)| !text.trim().is_empty());
        let open = if latest.is_none_or(|l| i <= l) { " open" } else { "" };
        let newest = if latest == Some(i) { " <b>Latest</b>" } else { "" };
        let areas: Vec<&str> = groups.iter().map(|(name, _)| *name).filter(|n| !n.is_empty() && *n != "Other").collect();
        let _ = writeln!(
            body,
            "<details class=\"release\" id=\"{id}\"{open}>\n<summary><h2>{number}</h2><span class=\"release-meta\">{long}{newest}</span><small>{}</small></summary>",
            esc(&areas.join(", "))
        );
        let mut parts = String::new();
        let mut changes = String::new();
        for (name, text) in &groups {
            changes.push_str("<section class=\"change-group\">\n");
            if !name.is_empty() {
                let (part, name) = (format!("{id}-{}", slug(name)), esc(name));
                let count = text.lines().filter(|l| l.starts_with("- ")).count();
                let _ = writeln!(parts, "<a href=\"#{part}\">{name} <span>{count}</span></a>");
                let _ = writeln!(changes, "<h3 id=\"{part}\">{name}</h3>");
            }
            let mut item = Vec::new();
            let mut depth = 0;
            for ev in Parser::new_ext(text, opts) {
                let ev = match ev {
                    Event::Code(code) => keys(&code).map_or(Event::Code(code), |k| Event::InlineHtml(k.into())),
                    Event::Text(t) => Event::Text(menu_path(&t).into()),
                    Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
                        Event::Start(Tag::Link { link_type, dest_url: site_link(&dest_url).into(), title, id })
                    }
                    ev => ev,
                };
                match ev {
                    Event::Start(Tag::Item) => depth += 1,
                    Event::End(TagEnd::Item) => depth -= 1,
                    _ => {}
                }
                let done = depth == 0 && matches!(ev, Event::End(TagEnd::Item));
                if depth > 0 || done {
                    item.push(ev);
                } else {
                    html::push_html(&mut changes, std::iter::once(ev));
                }
                if done {
                    changes.push_str(&change(std::mem::take(&mut item), ctx));
                }
            }
            changes.push_str("</section>\n");
        }
        if r.date.is_some() {
            let _ = writeln!(parts, "<a class=\"release-link\" href=\"{}/releases/tag/{id}\">Download MapCraft {number}</a>", ctx.repo);
        }
        let _ = write!(body, "<nav class=\"release-parts\" aria-label=\"Parts of {number}\">\n{parts}</nav>\n{changes}");
        body.push_str("</details>\n");
    }
    nav.push_str("</ul>\n</div>\n");
    // Previews of the page's link name its top version and describe what that version adds.
    let mut text = String::from("# MapCraft patch notes\n\n");
    if let Some(r) = releases.first() {
        text = format!("# MapCraft {} patch notes\n\n", r.version.trim_start_matches('v'));
        let changes: Vec<&str> = r.text.lines().filter_map(|l| l.strip_prefix("- ")).collect();
        let new = changes.iter().filter_map(|l| l.strip_prefix("**New ")?.split_once(":** ")).map(|(_, l)| l);
        for line in new.chain(changes.iter().copied().filter(|l| !l.starts_with("**New "))) {
            let _ = writeln!(text, "{line}\n");
        }
    }
    let p = page("patchnotes".into(), "changelog/index.html".into(), "Changelog", String::new(), text);
    layout(&p, ctx, &body, &nav, "")
}

/// The way from the changelog to a page of the site that patch notes link by its full address.
fn site_link(url: &str) -> String {
    let Some(path) = url.strip_prefix(SITE) else { return url.to_string() };
    if path.is_empty() || path.ends_with('/') { format!("../{path}index.html") } else { format!("../{path}") }
}

/// One change, its list item's events. The first guide section it links that has a picture shows beside it, its steps folded.
fn change(item: Vec<Event>, ctx: &Ctx) -> String {
    let new = item.iter().find_map(|e| if let Event::Text(t) = e { Some(t.starts_with("New ")) } else { None }) == Some(true);
    let guide = item.iter().find_map(|e| if let Event::Start(Tag::Link { dest_url, .. }) = e { guide_part(dest_url, ctx) } else { None });
    let end = item.len().saturating_sub(1);
    let mut text = String::new();
    html::push_html(&mut text, item.into_iter().take(end).skip(1));
    let class = if new { "change new" } else { "change" };
    match guide {
        Some(guide) => format!("<li class=\"{class} has-picture\">\n<p>{text}</p>\n{guide}</li>\n"),
        None => format!("<li class=\"{class}\">{text}</li>\n"),
    }
}

/// The picture and folded steps of the guide section at `url`, a link from the changelog; `None` without a picture.
fn guide_part(url: &str, ctx: &Ctx) -> Option<String> {
    let (path, id) = url.split_once('#')?;
    let p = ctx.pages.iter().find(|p| !p.link_only && path.strip_prefix("../") == Some(p.out.as_str()))?;
    let anchor = format!("<a id=\"{id}\">");
    let mut parts = p.text.split("\n## ").flat_map(|part| part.split("\n### ")).filter_map(|part| part.split_once('\n'));
    let (heading, text) = parts.find(|(heading, text)| slug(heading) == id || text.contains(&anchor))?;
    let text: String = text.lines().filter(|l| !l.starts_with("<a id=")).flat_map(|l| [l, "\n"]).collect();
    let dir = p.out.rsplit_once('/').map_or("", |(d, _)| d);
    let html = markdown(&text, p, ctx, false).0.replace("\"img/", &format!("\"../{dir}/img/")).replace("href=\"#", &format!("href=\"{path}#"));
    let (steps, pictures) = html.split_at_checked(html.find("<figure")?)?;
    let picture = pictures.split_inclusive("</figure>").next()?;
    let steps = steps.split_inclusive("</ol>").next()?;
    Some(format!(
        "{picture}\n<details class=\"how\">\n<summary>Show me how</summary>\n<div class=\"block-text\">\n{steps}</div>\n<p><a href=\"{url}\">{}</a> in the {}</p>\n</details>\n",
        esc(&heading.replace('`', "")),
        p.section.replace("For developers", "developer docs")
    ))
}

/// A block of a page: the text under one heading, and the screenshots that go beside it.
struct Block<'a> {
    level: usize,
    text: Vec<Event<'a>>,
    media: String,
    wide: String,
    /// Wide pictures written before any text, shown right under the heading.
    lead: String,
}

impl Block<'_> {
    fn html(mut self) -> String {
        let mut head = String::new();
        if !self.lead.is_empty() && !self.text.is_empty() {
            html::push_html(&mut head, self.text.drain(..1));
            head = format!("{head}<div class=\"block-lead\">\n{}</div>\n", self.lead);
        }
        let mut text = String::new();
        html::push_html(&mut text, self.text.into_iter());
        if self.level == 0 {
            return text + &self.wide;
        }
        let (class, media) =
            if self.media.is_empty() { ("", String::new()) } else { (" has-media", format!("<div class=\"block-media\">\n{}</div>\n", self.media)) };
        let wide = if self.wide.is_empty() { String::new() } else { format!("<div class=\"block-wide\">\n{}</div>\n", self.wide) };
        let kind = if self.level == 1 { "intro" } else { "block" };
        let class = if head.is_empty() { class.to_string() } else { format!("{class} has-lead") };
        format!("<section class=\"{kind} l{}{class}\">\n{head}<div class=\"block-text\">\n{text}</div>\n{media}{wide}</section>\n", self.level)
    }
}

/// Markdown to HTML with heading anchors, wrapped tables, keycaps for chords, links rewritten to
/// generated pages or to the repository on GitHub, and, with `blocks`, one section per heading.
fn markdown(text: &str, p: &Page, ctx: &Ctx, blocks: bool) -> (String, Vec<Heading>) {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_GFM;
    let dir = ctx.root.join(p.src.rsplit_once('/').map_or("", |(d, _)| d));
    let mut done: Vec<Block> = Vec::new();
    let mut block = Block { level: if blocks { 1 } else { 0 }, text: Vec::new(), media: String::new(), wide: String::new(), lead: String::new() };
    let mut toc = Vec::new();
    let mut ids = BTreeSet::new();
    let mut heading: Option<(usize, Vec<Event>)> = None;
    let mut para: Option<Vec<Event>> = None;
    let (mut table, mut bold) = (false, false);
    // The block that starts a page's reference part, and its headings with their levels.
    let mut more: Option<(usize, Vec<(usize, String)>)> = None;
    for ev in Parser::new_ext(text, opts) {
        let ev = match ev {
            Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
                Event::Start(Tag::Link { link_type, dest_url: link(&dest_url, &p.src, &p.out, ctx).into(), title, id })
            }
            // A lone number on a developer page is a value, not a key.
            Event::Code(code) => match keys(&code).filter(|_| p.section != "For developers" || !code.bytes().all(|b| b.is_ascii_digit())) {
                Some(h) => Event::InlineHtml(h.into()),
                None if table => Event::InlineHtml(table_code(&code).into()),
                None if code.contains("--") => Event::InlineHtml(flags(&code).into()),
                None => Event::Code(code),
            },
            Event::Start(Tag::Strong) | Event::End(TagEnd::Strong) => {
                bold = !bold;
                ev
            }
            Event::Text(t) if bold => Event::Text(menu_path(&t).into()),
            Event::Start(Tag::Table(align)) => {
                table = true;
                block.text.push(Event::Html("<div class=\"table-wrap\">".into()));
                Event::Start(Tag::Table(align))
            }
            Event::End(TagEnd::Table) => {
                table = false;
                block.text.push(Event::End(TagEnd::Table));
                Event::Html("</div>\n".into())
            }
            Event::Start(Tag::Paragraph) if heading.is_none() => {
                para = Some(Vec::new());
                continue;
            }
            Event::End(TagEnd::Paragraph) if heading.is_none() => {
                let buf = para.take().unwrap_or_default();
                match figures(&buf, &dir) {
                    Some(figs) => {
                        // Only the heading so far: the picture leads the block.
                        let first = blocks && block.level > 1 && block.text.len() <= 1;
                        for (wide, fig) in figs {
                            match (wide, first) {
                                (true, true) => block.lead.push_str(&fig),
                                (true, false) => block.wide.push_str(&fig),
                                _ if !blocks => block.wide.push_str(&fig),
                                _ => block.media.push_str(&fig),
                            }
                        }
                    }
                    // Bare anchors take no line of their own.
                    None if buf.iter().all(|e| matches!(e, Event::InlineHtml(_) | Event::SoftBreak)) => block.text.extend(buf),
                    None => {
                        block.text.push(Event::Start(Tag::Paragraph));
                        block.text.extend(buf);
                        block.text.push(Event::End(TagEnd::Paragraph));
                    }
                }
                continue;
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let level = level as usize;
                if blocks && (2..=3).contains(&level) {
                    let next = Block { level, text: Vec::new(), media: String::new(), wide: String::new(), lead: String::new() };
                    done.push(std::mem::replace(&mut block, next));
                }
                heading = Some((level, Vec::new()));
                continue;
            }
            Event::End(TagEnd::Heading(_)) => {
                let Some((level, inner)) = heading.take() else { continue };
                let text: String = inner
                    .iter()
                    .filter_map(|e| match e {
                        Event::Text(t) | Event::Code(t) => Some(t.as_ref()),
                        _ => None,
                    })
                    .collect();
                let id = unique(slug(&text), &mut ids);
                let mut h = String::new();
                html::push_html(&mut h, inner.into_iter());
                let anchor = if level > 1 { format!("<a class=\"anchor\" href=\"#{id}\" aria-hidden=\"true\" tabindex=\"-1\">#</a>") } else { String::new() };
                if level == 2 {
                    toc.push(Heading { id: id.clone(), text: text.clone() });
                }
                if blocks && level == 2 && text == "More detail" {
                    more = Some((done.len(), Vec::new()));
                    continue;
                }
                if let Some((_, names)) = &mut more {
                    names.push((level, text.clone()));
                }
                Event::Html(format!("<h{level} id=\"{id}\">{h}{anchor}</h{level}>\n").into())
            }
            other => other,
        };
        match (&mut heading, &mut para) {
            (Some((_, inner)), _) => inner.push(ev),
            (None, Some(buf)) => buf.push(ev),
            (None, None) => block.text.push(ev),
        }
    }
    done.push(block);
    let mut out = String::new();
    // The shortcuts page's lists flow in columns.
    let mut columns = false;
    for (i, b) in done.into_iter().enumerate() {
        let list = p.src == SHORTCUTS && b.level == 3 && more.as_ref().is_none_or(|(at, _)| i < *at);
        if list != columns {
            // `keys.js` fills the finder.
            if list && !out.contains("class=\"finder\"") {
                out.push_str("<div class=\"finder\"></div>\n");
            }
            out.push_str(if list { "<div class=\"key-groups\">\n" } else { "</div>\n" });
            columns = list;
        }
        if let Some((_, names)) = more.as_ref().filter(|(at, _)| *at == i) {
            // Only the biggest headings.
            let top = names.iter().map(|(level, _)| *level).min();
            let names: Vec<&str> = names.iter().filter(|(level, _)| Some(*level) == top).map(|(_, name)| name.as_str()).collect();
            let _ = writeln!(out, "<details class=\"more\" id=\"more-detail\">\n<summary>More detail<small>{}</small></summary>", esc(&names.join(", ")));
        }
        // A block whose heading became the fold has nothing left in it.
        if !b.text.is_empty() || !b.media.is_empty() || !b.wide.is_empty() || !b.lead.is_empty() {
            out.push_str(&b.html());
        }
    }
    if more.is_some() {
        out.push_str("</details>\n");
    }
    (out, toc)
}

/// `window.MAPCRAFT_SEARCH`: one entry per page block, with the anchor its heading gets on the page.
fn search_index(pages: &[Page]) -> String {
    let mut out = String::from("window.MAPCRAFT_SEARCH=[\n");
    for p in pages.iter().filter(|p| !p.link_only) {
        let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_GFM;
        let mut ids = BTreeSet::new();
        let mut blocks: Vec<(String, String, String)> = vec![(String::new(), String::new(), String::new())];
        let mut heading: Option<(usize, String)> = None;
        for ev in Parser::new_ext(&p.text, opts) {
            match ev {
                Event::Start(Tag::Heading { level, .. }) => heading = Some((level as usize, String::new())),
                Event::End(TagEnd::Heading(_)) => {
                    let Some((level, text)) = heading.take() else { continue };
                    let id = unique(slug(&text), &mut ids);
                    if (2..=3).contains(&level) {
                        blocks.push((text, id, String::new()));
                    }
                }
                // A keycap span adds nothing to a heading's anchor, as in `markdown`.
                Event::Code(t) if heading.is_some() && keys(&t).is_some() => {}
                Event::Text(t) | Event::Code(t) => match (&mut heading, blocks.last_mut()) {
                    (Some((_, h)), _) => h.push_str(&t),
                    (None, Some((_, _, body))) => body.push_str(&t),
                    (None, None) => {}
                },
                Event::SoftBreak | Event::HardBreak | Event::End(TagEnd::Paragraph | TagEnd::Item | TagEnd::TableCell | TagEnd::CodeBlock) => {
                    if let Some((_, _, body)) = blocks.last_mut() {
                        body.push(' ');
                    }
                }
                _ => {}
            }
        }
        for (heading, id, body) in blocks {
            let body = body.split_whitespace().collect::<Vec<_>>().join(" ");
            if heading.is_empty() && body.is_empty() {
                continue;
            }
            let url = if id.is_empty() { p.out.clone() } else { format!("{}#{id}", p.out) };
            let _ = writeln!(out, "[{},{},{},{},{}],", json(&p.title), json(p.section), json(&heading), json(&url), json(&body));
        }
    }
    out.push_str("];\n");
    out
}

/// A JSON string literal.
fn json(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 2);
    s.push('"');
    for c in text.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '<' => s.push_str("\\u003c"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(s, "\\u{:04x}", u32::from(c));
            }
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

/// The figures of a paragraph that holds only images, as (spans the block, HTML).
fn figures(events: &[Event], dir: &Path) -> Option<Vec<(bool, String)>> {
    let mut out = Vec::new();
    let mut image: Option<(String, String, String)> = None;
    for e in events {
        match (e, &mut image) {
            (Event::Start(Tag::Image { dest_url, title, .. }), None) => image = Some((dest_url.to_string(), title.to_string(), String::new())),
            (Event::End(TagEnd::Image), Some(_)) => {
                let (url, title, alt) = image.take()?;
                out.push(figure(&url, &title, &alt, dir));
            }
            (Event::Text(t), Some((_, _, alt))) => alt.push_str(t),
            (Event::SoftBreak | Event::HardBreak, None) => {}
            (Event::Text(t), None) if t.trim().is_empty() => {}
            _ => return None,
        }
    }
    (!out.is_empty()).then_some(out)
}

fn figure(url: &str, title: &str, alt: &str, dir: &Path) -> (bool, String) {
    let (path, wide) = url.strip_suffix("#wide").map_or((url, false), |p| (p, true));
    let dims = webp_size(&dir.join(path));
    let size = dims.map_or_else(String::new, |(w, h)| format!(" width=\"{w}\" height=\"{h}\""));
    let caption = if title.is_empty() { String::new() } else { format!("<figcaption>{}</figcaption>", esc(title)) };
    let spec = fs::read_to_string(dir.join(path).with_extension("areas")).ok();
    let path = esc(path);
    let img = format!("<img src=\"{path}\" alt=\"{}\"{size} loading=\"lazy\" decoding=\"async\">", esc(alt));
    if let (Some(spec), Some(dims)) = (spec, dims) {
        return (
            wide,
            format!("<figure class=\"shot has-areas\"><div class=\"areas-frame\"><a href=\"{path}\">{img}</a>{}</div>{caption}</figure>\n", areas(&spec, dims)),
        );
    }
    (wide, format!("<figure class=\"shot\"><a href=\"{path}\">{img}</a>{caption}</figure>\n"))
}

/// Outlines and numbered pins for a picture's `.areas` file: a line per item of the numbered list by
/// it (pins stay inside the picture), with its spots split by `;` as `x,y,width,height` in the picture's pixels, and `,x,y` for a pin
/// that is not in the middle, or `-` for an item without one; `areas.js` ties each pin to its item.
fn areas(spec: &str, (w, h): (u32, u32)) -> String {
    let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
    let mut out = String::new();
    let lines = spec.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    for (n, line) in (1..).zip(lines) {
        for (i, spot) in line.split(';').enumerate() {
            let v: Vec<f64> = spot.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            let (x, y, aw, ah, px, py) = match v.as_slice() {
                [x, y, aw, ah] => (x, y, aw, ah, x + aw / 2.0, y + ah / 2.0),
                [x, y, aw, ah, px, py] => (x, y, aw, ah, *px, *py),
                _ => continue,
            };
            let (l, t, pw, ph) = (x / w * 100.0, y / h * 100.0, aw / w * 100.0, ah / h * 100.0);
            // An item's other pins do the same, so the keyboard and screen readers skip them.
            let skip = if i > 0 { " tabindex=\"-1\" aria-hidden=\"true\"" } else { "" };
            let _ = write!(
                out,
                "<div class=\"area\" data-n=\"{n}\" style=\"left:{l:.2}%;top:{t:.2}%;width:{pw:.2}%;height:{ph:.2}%\"></div><button type=\"button\" class=\"pin\" data-n=\"{n}\" aria-label=\"Show area {n}\"{skip} style=\"left:clamp(14px,{:.2}%,100% - 14px);top:clamp(14px,{:.2}%,100% - 14px)\">{n}</button>",
                px / w * 100.0,
                py / h * 100.0
            );
        }
    }
    out
}

/// Width and height of a WebP image, from its header.
fn webp_size(path: &Path) -> Option<(u32, u32)> {
    let b = fs::read(path).ok()?;
    let le = |at: usize, n: usize| b.get(at..at + n).map(|s| s.iter().rev().fold(0u32, |a, &x| (a << 8) | u32::from(x)));
    match b.get(12..16)? {
        b"VP8X" => Some((le(24, 3)? + 1, le(27, 3)? + 1)),
        b"VP8L" => le(21, 4).map(|v| ((v & 0x3fff) + 1, ((v >> 14) & 0x3fff) + 1)),
        b"VP8 " => Some((le(26, 2)? & 0x3fff, le(28, 2)? & 0x3fff)),
        _ => None,
    }
}

/// A link to another rendered Markdown file becomes a link to its page; any other repository path
/// goes to GitHub.
fn link(url: &str, src: &str, from: &str, ctx: &Ctx) -> String {
    if url.starts_with('#') || url.contains("://") || url.starts_with("mailto:") {
        return url.to_string();
    }
    let (path, frag) = url.split_once('#').map_or((url, String::new()), |(p, f)| (p, format!("#{f}")));
    let dir = src.rsplit_once('/').map_or("", |(d, _)| d);
    let Some(target) = normalize(&format!("{dir}/{path}")) else { return url.to_string() };
    match ctx.pages.iter().find(|p| p.src == target && !p.link_only) {
        Some(p) => format!("{}{}{frag}", up(from), p.out),
        None => format!("{}/blob/main/{target}{frag}", ctx.repo),
    }
}

/// Resolves `.` and `..` in a repository path; `None` when it climbs out of the repository.
fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// The way back to the site root from a page.
fn up(page: &str) -> String {
    "../".repeat(page.matches('/').count())
}

/// Keycaps for a code span that is only key chords, such as `Ctrl+Shift+M` or `Alt+Right Click, F1`.
fn keys(code: &str) -> Option<String> {
    let chords: Vec<Vec<&str>> = code.split(", ").map(|c| c.split('+').map(str::trim).collect()).collect();
    if !chords.iter().flatten().all(|k| is_key(k)) {
        return None;
    }
    let html: Vec<String> = chords.iter().map(|c| c.iter().map(|k| format!("<kbd>{}</kbd>", esc(k))).collect::<Vec<_>>().join("+")).collect();
    // A line may break between two shortcuts, not inside one.
    Some(format!("<span class=\"keys\">{}</span>", html.join("</span>, <span class=\"keys\">")))
}

fn is_key(k: &str) -> bool {
    const NAMED: &[&str] = &[
        "Ctrl",
        "Shift",
        "Alt",
        "Cmd",
        "Space",
        "Delete",
        "Home",
        "End",
        "Enter",
        "Esc",
        "Escape",
        "Tab",
        "Backspace",
        "Minus",
        "Plus",
        "Comma",
        "Period",
        "Slash",
        "PageUp",
        "PageDown",
        "Insert",
        "Up",
        "Down",
        "Left",
        "Right",
        "[",
        "]",
        "Click",
        "Drag",
        "Right Click",
        "Right Drag",
        "Middle Drag",
        "Double-click",
        "Scroll",
        "WASD",
        "Arrow keys",
    ];
    let function = k.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=12).contains(&n));
    NAMED.contains(&k) || function || (k.len() == 1 && k.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
}

/// A page's address, with a folder's index page as the folder.
fn address(out: &str) -> String {
    format!("{SITE}{}", out.strip_suffix("index.html").unwrap_or(out))
}

/// The text before a page's first section, whole paragraphs up to about 200 characters, for search results and link previews.
fn description(text: &str) -> String {
    let mut out = String::new();
    let mut part = String::new();
    let mut title = false;
    for ev in Parser::new_ext(text, Options::ENABLE_TABLES | Options::ENABLE_GFM) {
        match ev {
            Event::Start(Tag::Heading { level, .. }) if level as usize == 1 => title = true,
            Event::End(TagEnd::Heading(_)) => title = false,
            Event::Start(Tag::Heading { .. } | Tag::Table(_) | Tag::CodeBlock(_)) => break,
            Event::Start(Tag::Image { .. }) => title = true,
            Event::End(TagEnd::Image) => title = false,
            Event::Text(t) | Event::Code(t) if !title => part.push_str(&t),
            Event::SoftBreak if !title => part.push(' '),
            Event::End(TagEnd::Paragraph | TagEnd::Item) => {
                let next = part.trim();
                if !out.is_empty() && out.len() + next.len() > 240 {
                    break;
                }
                if !out.is_empty() && !next.is_empty() {
                    out.push(' ');
                }
                out.push_str(next);
                part.clear();
            }
            _ => {}
        }
    }
    out
}

/// What search engines and link previews, such as Discord's, read: the page's address, description and first picture.
fn preview(p: &Page, body: &str) -> String {
    // On the changelog, only the top version's pictures.
    let top = body.split("</details>\n<details class=\"release\"").next().unwrap_or(body);
    let img = top.split("<img ").nth(1).and_then(|i| i.split('>').next()).unwrap_or_default();
    let dir = p.out.rsplit_once('/').map_or("", |(d, _)| d);
    let own = attr(img, "src").and_then(|src| normalize(&format!("{dir}/{src}"))).zip(attr(img, "width").zip(attr(img, "height")));
    let (image, (width, height)) = own.unwrap_or_else(|| ("assets/hero-cenote.webp".into(), ("2000", "1319")));
    let (url, title, about) = (address(&p.out), esc(&p.title), esc(&description(&p.text)));
    let about = if about.is_empty() { title.clone() } else { about };
    format!(
        r#"<link rel="canonical" href="{url}">
<meta name="description" content="{about}">
<meta property="og:site_name" content="MapCraft">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{about}">
<meta property="og:url" content="{url}">
<meta property="og:image" content="{SITE}{image}">
<meta property="og:image:width" content="{width}">
<meta property="og:image:height" content="{height}">
<meta name="twitter:card" content="summary_large_image">"#
    )
}

/// `own_nav` replaces the sidebar's page list; `toc`, the page's sections, goes under the page in
/// that list, or is the sidebar of a section with one page.
fn layout(p: &Page, ctx: &Ctx, body: &str, own_nav: &str, toc: &str) -> String {
    let base = up(&p.out);
    let repo = ctx.repo;
    let mut nav = own_nav.to_string();
    // Each section has its own sidebar; the header switches between them.
    for section in SECTIONS.into_iter().filter(|s| *s == p.section && own_nav.is_empty()) {
        let class = section.to_lowercase();
        let _ = writeln!(nav, "<div class=\"side-section {class}\">\n<p class=\"side-title\">{section}</p>");
        let mut group: Option<&str> = None;
        for q in ctx.pages.iter().filter(|q| q.section == section) {
            if group != Some(q.group.as_str()) {
                if group.is_some() {
                    nav.push_str("</ul>\n");
                }
                if !q.group.is_empty() {
                    // On the overview, whose chapters are the groups, the group names lead to them.
                    let id = format!("<a href=\"#{}\">", slug(&q.group));
                    let (open, close) = if toc.contains(&id) { (id.as_str(), "</a>") } else { ("", "") };
                    let _ = writeln!(nav, "<p class=\"side-group\">{open}{}{close}</p>", esc(&q.group));
                }
                nav.push_str("<ul>\n");
                group = Some(q.group.as_str());
            }
            let title = if q.out.ends_with("/index.html") && !q.link_only { "Overview" } else { q.title.as_str() };
            let current = if q.out == p.out { " aria-current=\"page\"" } else { "" };
            let _ = writeln!(
                nav,
                "<li><a href=\"{base}{}\"{current}>{}</a>{}</li>",
                q.out,
                esc(title),
                if q.out == p.out && title != "Overview" { toc } else { "" }
            );
        }
        if group.is_some() {
            nav.push_str("</ul>\n");
        }
        nav.push_str("</div>\n");
    }
    let siblings: Vec<&Page> = ctx.pages.iter().filter(|q| q.section == p.section && !q.link_only).collect();
    let summary = match (own_nav.is_empty(), siblings.len() > 1) {
        (false, _) => "Versions".to_string(),
        (true, true) => format!("{} pages", p.section.replace("For developers", "Developer")),
        (true, false) => {
            nav = format!("<p class=\"side-title\">On this page</p>\n{toc}");
            "On this page".to_string()
        }
    };
    let side = format!(
        "<nav class=\"side\" aria-label=\"{section}\">\n<details class=\"side-menu\" id=\"side-menu\">\n<summary>{summary}</summary>\n{nav}</details>\n</nav>\n",
        section = p.section
    );
    let at = siblings.iter().position(|q| q.out == p.out).unwrap_or(0);
    let mut pager = String::new();
    let prev = at.checked_sub(1).and_then(|i| siblings.get(i));
    let next = siblings.get(at + 1);
    if prev.is_some() || next.is_some() {
        pager.push_str("<nav class=\"pager\" aria-label=\"Previous and next page\">\n");
        if let Some(q) = prev {
            let _ = writeln!(pager, "<a class=\"prev\" href=\"{base}{}\"><span>Previous</span>{}</a>", q.out, esc(&q.title));
        }
        if let Some(q) = next {
            let _ = writeln!(pager, "<a class=\"next\" href=\"{base}{}\"><span>Next</span>{}</a>", q.out, esc(&q.title));
        }
        pager.push_str("</nav>\n");
    }
    let current = |s: &str| if p.section == s { " aria-current=\"true\"" } else { "" };
    format!(
        r##"<!doctype html>
<html lang="en" data-repo="{repo}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
{preview}
<meta name="color-scheme" content="light dark">
<meta name="theme-color" content="#0c0d0f">
<link rel="icon" href="{base}assets/mapcraft.svg" type="image/svg+xml">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link rel="stylesheet" href="{FONTS}">
<link rel="stylesheet" href="{base}style.css">
</head>
<body class="docs-page {kind}">

<a class="skip" href="#main">Skip to content</a>
<header class="top">
	<div class="top-inner">
		<a class="brand" href="{base}index.html"><img src="{base}assets/mapcraft.svg" width="28" height="28" alt="">MapCraft</a>
		{SEARCH}
		<nav aria-label="Site">
			<a class="opt" href="{base}index.html#download">Download</a>
			<a href="{base}tutorial/index.html"{tutorial}>Tutorial</a>
			<a href="{base}guide/index.html"{guide}>User Guide</a>
			<a href="{base}technical/index.html"{technical}>For developers</a>
			<a href="{base}changelog/index.html"{changelog}>Changelog</a>
			<a href="{repo}">GitHub</a>
		</nav>
	</div>
</header>

<div class="doc-shell">
{side}<main class="doc" id="main">
{body}{pager}<p class="doc-source"><a href="{repo}/blob/main/{src}">Edit this page on GitHub</a></p>
</main>
</div>

<footer class="foot">
	<div class="foot-inner">
		<p>MapCraft is made by <a href="https://github.com/bearlikelion">Mark</a> and is free under the <a href="{repo}/blob/main/LICENSE">MIT License</a>.</p>
		<p>Docs are built from the Markdown in the repository.</p>
	</div>
</footer>

<script src="{base}search.js" data-root="{base}" defer></script>
<script src="{base}areas.js" defer></script>
<script src="{base}viewer.js" defer></script>{keys}
<script>
	// Marks the section being read in the sidebar.
	const tocLinks = [...document.querySelectorAll(".toc a, .side-group a, .side-section.changelog a")];
	const heads = tocLinks.map((a) => document.getElementById(a.hash.slice(1))).filter(Boolean);
	if (heads.length) {{
		const mark = () => {{
			let at = 0;
			heads.forEach((h, i) => {{ if (h.getClientRects().length && h.getBoundingClientRect().top < innerHeight * 0.3) at = i; }});
			// The last section can be too short to reach the top.
			if (scrollY && scrollY + innerHeight > document.documentElement.scrollHeight - 2) at = heads.length - 1;
			tocLinks.forEach((a, i) => (i === at ? a.setAttribute("aria-current", "location") : a.removeAttribute("aria-current")));
		}};
		addEventListener("scroll", mark, {{ passive: true }});
		mark();
	}}
	// A link to something folded or filtered out shows it first.
	const unfold = () => {{
		const at = document.getElementById(decodeURIComponent(location.hash.slice(1)));
		const fold = at && at.closest("details");
		const only = document.getElementById("only-new");
		const shut = fold && !fold.open;
		if (shut) fold.open = true;
		const hidden = at && only && !at.getClientRects().length;
		if (hidden) only.checked = false;
		if (shut || hidden) at.scrollIntoView();
	}};
	addEventListener("hashchange", unfold);
	unfold();
	const menu = document.getElementById("side-menu");
	if (menu && matchMedia("(min-width: 1001px)").matches) menu.open = true;
	const here = document.querySelector(".side a[aria-current=page]");
	if (here && here.offsetTop > innerHeight / 2) here.closest(".side").scrollTop = here.offsetTop - 120;
</script>
</body>
</html>
"##,
        title = if p.title.contains("MapCraft") { esc(&p.title) } else { format!("{} | MapCraft", esc(&p.title)) },
        preview = preview(p, body),
        src = p.src,
        keys = if p.src == SHORTCUTS { format!("\n<script src=\"{base}keys.js\" defer></script>") } else { String::new() },
        kind = p.section.to_lowercase(),
        tutorial = current("Tutorial"),
        guide = current("User Guide"),
        technical = current("For developers"),
        changelog = current("Changelog"),
    )
}

/// The shortcuts page's lists: what the commands whose id starts so go under, the longest start winning.
const KEY_GROUPS: &[(&str, &[&str])] = &[
    ("Tools", &["tool."]),
    ("Look around", &["view."]),
    ("Select and undo", &["edit."]),
    (
        MOVE,
        &[
            "transform.",
            "tools.transform",
            "tools.move_to_p",
            "tools.array",
            "tools.randomize",
            "tools.ro",
            "tools.pitch",
            "tools.yaw",
            "tools.flip",
            "tools.place_pivot",
            "tools.drop",
            "tools.snap",
            "edit.dup",
        ],
    ),
    ("Grid and snapping", &["view.grid_s", "view.grid_l", "view.snap", "view.align", "view.pivot", "view.local"]),
    ("Build", &["tools.", "shape."]),
    ("Paint", &["tools.apply_m", "tools.clear_m", "tools.replace_m", "tools.place_decal", "tools.toggle_texture", "tools.shader", "material.", "shader."]),
    (
        "Group and reuse",
        &["tools.group", "tools.ungroup", "tools.mirror", "tools.tie", "tools.move_to_w", "tools.edit_link", "tools.make_link", "layer.", "prefab."],
    ),
    ("Hide and lock", &["view.hide", "view.isolate", "view.show_all", "view.lock", "view.unlock"]),
    ("Change the look", &["view.render", "view.slope", "view.color"]),
    ("Files", &["file."]),
    ("Panels", &["panel.", "inspector."]),
    ("Play and check", &["run.", "tools.check"]),
    ("Help and settings", &["help.", "edit.search", "edit.pref", "file.sdk"]),
    (IN_TOOLS, &["clip."]),
    ("Vertex and Edge tools", &["vertex."]),
    ("Face tool", &["face."]),
    ("Sculpt tool", &["sculpt.", "disp."]),
    ("While you grab something", &[]),
    ("UV editor", &["uv."]),
];
const MOVE: &str = "Move, turn and copy";
/// The first list of keys that only work inside a tool.
const IN_TOOLS: &str = "Clip tool";
/// Fixed keys have no id, so the first of these words in their description picks the list; the rest move things.
const FIXED_GROUPS: &[(&str, &str)] = &[
    ("UV", "UV editor"),
    ("grab", "While you grab something"),
    ("exact amount", "While you grab something"),
    ("bevel", "Vertex and Edge tools"),
    ("vertex handle", "Vertex and Edge tools"),
    ("loop of edges", "Vertex and Edge tools"),
    ("loop of faces", "Face tool"),
    ("row of faces", "Face tool"),
    ("Extrude the picked", "Face tool"),
    ("active face's", "Face tool"),
    ("Pick a face from", "Face tool"),
    ("Copy,", "Select and undo"),
    ("Cut", "Select and undo"),
    ("Paste", "Select and undo"),
    ("Cancel the current", "Select and undo"),
    ("clip", IN_TOOLS),
    ("Clip", IN_TOOLS),
    ("material", "Paint"),
    ("Extrude", "Build"),
    ("Slide a face", "Build"),
    ("3D camera", "Look around"),
    ("fly speed", "Look around"),
];

/// Where a fixed key's description turns to a special case, which only the editor's own list tells.
const ASIDES: &[&str] = &[", or ", ", unless ", ", leaving ", ", keeping ", ", in ", ", whichever ", ", across ", ", leave ", "; "];

/// The shortcut lists from the editor's code: what has a key, by what it is for, and what goes under More detail.
fn shortcut_lists(root: &Path) -> Result<(String, String)> {
    let ui = read(&root.join("crates/ui/src/shortcuts.rs"))?;
    let engine = read(&root.join("crates/engine/src/commands.rs"))?;
    let dialogs = read(&root.join("crates/ui/src/dialogs.rs"))?;
    let mut actions: Vec<[String; 3]> = Vec::new();
    for t in tuples(block(&ui, "UI_ACTIONS", "];")?) {
        if let [id, label, chord] = t.as_slice()
            // The clipboard's keys are fixed, so they are in the last table.
            && !["edit.cut", "edit.copy", "edit.paste", "edit.paste_in_place"].contains(&id.as_str())
        {
            actions.push([id.clone(), label.clone(), chord.clone()]);
        }
    }
    for spec in block(&engine, "const COMMANDS", "\n];")?.split("CommandSpec {").skip(1) {
        let field = |name: &str| spec.split_once(name).and_then(|(_, rest)| rest.split('"').nth(1)).map(String::from);
        let (Some(id), Some(label)) = (field("id: "), field("label: ")) else { continue };
        let chord = if spec.contains("shortcut: Some(") { field("shortcut: Some(").unwrap_or_default() } else { String::new() };
        actions.push([id, label, chord]);
    }
    let fixed = tuples(block(&dialogs, "const FIXED", "];")?);

    let cell = |chord: &str| if chord.is_empty() { "*none*".to_string() } else { format!("`{chord}`") };
    let presets = ["Hammer", "TrenchBroom", "Blender"];
    let overrides: Vec<Vec<Vec<String>>> = presets.iter().map(|name| Ok(tuples(block(&ui, &format!("Preset::{name} => &["), "],")?))).collect::<Result<_>>()?;
    let mut unique_ids: Vec<&String> = Vec::new();
    for id in overrides.iter().flatten().filter_map(|t| t.first()) {
        if !unique_ids.contains(&id) {
            unique_ids.push(id);
        }
    }
    let mut more = String::new();
    let _ = writeln!(
        more,
        "### Presets\n\nThese change when you pick another preset; everything else keeps its key.\n\n| Action | {} |\n|---|---|---|---|",
        presets.join(" | ")
    );
    for id in &unique_ids {
        let Some(action) = actions.iter().find(|a| &a[0] == *id) else { continue };
        let pick = |list: &Vec<Vec<String>>| list.iter().find(|t| t.first() == Some(*id)).and_then(|t| t.get(1).cloned()).unwrap_or_else(|| action[2].clone());
        let chords: Vec<String> = overrides.iter().map(pick).collect();
        if chords.iter().any(|c| *c != action[2]) {
            let _ = writeln!(more, "| {} | {} |", action[1], chords.iter().map(|c| cell(c)).collect::<Vec<_>>().join(" | "));
        }
    }
    more.push_str("\n### Commands without a key\n\nYou can give any of these a key of your own.\n\n");
    for [_, label, _] in actions.iter().filter(|a| a[2].is_empty()) {
        let _ = writeln!(more, "- {label}");
    }

    let group = |id: &str| {
        let starts = KEY_GROUPS.iter().flat_map(|(g, starts)| starts.iter().map(move |s| (*g, *s)));
        starts.filter(|(_, s)| id.starts_with(s)).max_by_key(|(_, s)| s.len()).map_or("Build", |(g, _)| g)
    };
    let fixed_group = |label: &str| FIXED_GROUPS.iter().find(|(word, _)| label.contains(word)).map_or(MOVE, |(_, g)| *g);
    let mut lists = String::new();
    for (g, _) in KEY_GROUPS {
        if *g == IN_TOOLS {
            lists.push_str("## Keys inside a tool\n\nWhile you use one of these, its keys win over the ones above.\n\n");
        }
        let _ = writeln!(lists, "### {g}\n\n| Action | Shortcut |\n|---|---|");
        // A command with a key only in another preset is listed too; the page shows it once that preset is picked.
        for [_, label, chord] in actions.iter().filter(|a| group(&a[0]) == *g && (!a[2].is_empty() || unique_ids.contains(&&a[0]))) {
            let _ = writeln!(lists, "| {} | {} |", label.trim_start_matches("Sculpt: "), cell(chord));
        }
        for t in &fixed {
            if let [label, chord] = t.as_slice()
                && fixed_group(label) == *g
            {
                let end = ASIDES.iter().filter_map(|a| label.find(a)).min().unwrap_or(label.len());
                let label = label[..end].replace(" in the Face tool", "").replace(" in the Edge tool", "");
                let _ = writeln!(lists, "| {label} | {} |", cell(chord));
            }
        }
        lists.push('\n');
    }
    Ok((lists, more))
}

/// The text of `src` from `start` to the first `end` after it.
fn block<'a>(src: &'a str, start: &str, end: &str) -> Result<&'a str> {
    let from = src.find(start).ok_or_else(|| format!("`{start}` not found"))?;
    let rest = &src[from..];
    Ok(rest.find(end).map_or(rest, |i| &rest[..i]))
}

/// The string literals of each parenthesized tuple in `block`.
fn tuples(block: &str) -> Vec<Vec<String>> {
    block
        .split('(')
        .skip(1)
        .filter_map(|s| {
            let inner = s.split(')').next()?;
            let parts: Vec<String> = inner.split('"').skip(1).step_by(2).map(String::from).collect();
            (!parts.is_empty()).then_some(parts)
        })
        .collect()
}

/// `text` with `new` between the markers called `name`, or `None` without them.
fn splice(text: &str, name: &str, new: &str) -> Option<String> {
    let (start, end) = (format!("<!-- {name}:start -->"), format!("<!-- {name}:end -->"));
    let (head, rest) = text.split_once(&start)?;
    let (_, tail) = rest.split_once(&end)?;
    Some(format!("{head}{start}\n\n{new}\n{end}{tail}"))
}

fn links(text: &str) -> Vec<String> {
    Parser::new(text)
        .filter_map(|e| match e {
            Event::Start(Tag::Link { dest_url, .. }) => Some(dest_url.to_string()),
            _ => None,
        })
        .collect()
}

fn slug(text: &str) -> String {
    let mut s = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_alphanumeric() {
            s.push(c);
        } else if (c == ' ' || c == '-' || c == '_') && !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-');
    if s.is_empty() { "section".into() } else { s.into() }
}

fn unique(id: String, seen: &mut BTreeSet<String>) -> String {
    let mut candidate = id.clone();
    let mut n = 2;
    while !seen.insert(candidate.clone()) {
        candidate = format!("{id}-{n}");
        n += 1;
    }
    candidate
}

fn attr<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    html.split_once(&format!("{name}=\""))?.1.split('"').next()
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A menu path, where a line breaks after the `>` and never before it.
fn menu_path(text: &str) -> String {
    text.replace(" > ", "\u{a0}> ")
}

/// Code in a table cell, where a narrow screen may break a long name after a joint, never inside a word.
fn table_code(code: &str) -> String {
    if code.len() < 14 {
        return format!("<code>{}</code>", esc(code));
    }
    let joints: String =
        code.char_indices().flat_map(|(i, c)| [Some(c), (matches!(c, '_' | '/' | '.' | '-' | '(') && i > 0).then_some('\u{200b}')]).flatten().collect();
    format!("<code>{}</code>", esc(&joints).replace('\u{200b}', "<wbr>"))
}

/// Code with options in it, where a line never breaks between `--` and the option's name.
fn flags(code: &str) -> String {
    let words: Vec<String> = code.split(' ').map(|w| if w.contains("--") { format!("<span class=\"keys\">{}</span>", esc(w)) } else { esc(w) }).collect();
    format!("<code>{}</code>", words.join(" "))
}

fn stem(name: &str) -> &str {
    let file = name.rsplit('/').next().unwrap_or(name);
    file.strip_suffix(".md").unwrap_or(file)
}

fn md_files(dir: &Path) -> Result<Vec<String>> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort();
    Ok(names)
}

fn copy_dir(from: &Path, to: &Path, skip: &[&str]) -> Result<()> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?.flatten() {
        let name = entry.file_name();
        if skip.iter().any(|s| name == *s) {
            continue;
        }
        let (src, dst) = (entry.path(), to.join(&name));
        if src.is_dir() {
            copy_dir(&src, &dst, &[])?;
        } else {
            fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
        }
    }
    Ok(())
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_page(src: &str, out: &str, text: &str) -> Page {
        page(src.into(), out.into(), "User Guide", String::new(), text.into())
    }

    #[test]
    fn area_pins_can_sit_beside_their_area_and_items_can_have_none() {
        let html = areas("# comment\n-\n0,0,50,50\n0,0,10,10,90,80; 20,20,10,10\n", (100, 100));
        assert!(!html.contains("data-n=\"1\""));
        assert!(html.contains(
            "class=\"pin\" data-n=\"2\" aria-label=\"Show area 2\" style=\"left:clamp(14px,25.00%,100% - 14px);top:clamp(14px,25.00%,100% - 14px)\""
        ));
        assert!(html.contains(
            "class=\"pin\" data-n=\"3\" aria-label=\"Show area 3\" style=\"left:clamp(14px,90.00%,100% - 14px);top:clamp(14px,80.00%,100% - 14px)\""
        ));
        assert!(
            html.contains("tabindex=\"-1\" aria-hidden=\"true\" style=\"left:clamp(14px,25.00%,100% - 14px);top:clamp(14px,25.00%,100% - 14px)\">3<"),
            "an item can have two spots"
        );
    }

    #[test]
    fn more_detail_folds_and_keeps_its_anchors() {
        let p = ctx_page("docs/guide/x.md", "guide/x.html", "# X\n\n## Do it\n\n1. Go.\n\n## More detail\n\n### Fine points\n\nText.\n");
        let ctx = Ctx { root: Path::new("."), pages: &[], repo: "r" };
        let (html, toc) = markdown(&p.text, &p, &ctx, true);
        let fold = html.find("<details class=\"more\" id=\"more-detail\">");
        assert!(fold > html.find("id=\"do-it\"") && fold < html.find("id=\"fine-points\""), "{html}");
        assert!(html.contains("<small>Fine points</small>") && html.trim_end().ends_with("</details>"), "{html}");
        assert!(toc.iter().any(|h| h.id == "more-detail"));
        let text = "# X\n\nSet `0`, press `B`.\n\n## More detail\n\n## Limits\n\n### Nodes\n\nText.\n";
        let p = page("docs/x.md".into(), "technical/x.html".into(), "For developers", String::new(), text.into());
        let (html, _) = markdown(&p.text, &p, &ctx, true);
        assert!(html.contains("<small>Limits</small>") && html.contains("<code>0</code>") && html.contains("<kbd>B</kbd>"), "{html}");
    }

    #[test]
    fn helpers() {
        assert_eq!(table_code("sun_<a>_energy"), "<code>sun_<wbr>&lt;a&gt;_<wbr>energy</code>");
        assert_eq!(menu_path("Tools > Brush"), "Tools\u{a0}> Brush");
        assert_eq!(table_code(".mcmap"), "<code>.mcmap</code>");
        assert_eq!(flags("git <x> --init"), "<code>git &lt;x&gt; <span class=\"keys\">--init</span></code>");
        assert_eq!(normalize("docs/../wit/plugin.wit").as_deref(), Some("wit/plugin.wit"));
        assert_eq!(normalize("/README.md").as_deref(), Some("README.md"));
        assert_eq!(normalize("docs/../../x"), None);
        assert_eq!(up("guide/views.html"), "../");
        assert_eq!(up("index.html"), "");
        assert_eq!(slug("The `.mcmap` format"), "the-mcmap-format");
        assert!(keys("Ctrl+Shift+M").is_some());
        assert!(keys("Alt+Right Click, Alt+Shift+Right Click").is_some());
        assert!(keys("F9").is_some());
        assert!(keys("+map").is_none());
        assert!(keys("sdk.toml").is_none());
        assert!(keys("C++").is_none());
        let t = splice("a\n<!-- shortcuts:start -->\nold\n<!-- shortcuts:end -->\nb", "shortcuts", "new\n").unwrap_or_default();
        assert!(t.contains("new") && !t.contains("old") && t.ends_with("b"));
        let card = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/hero-cenote.webp");
        assert_eq!(webp_size(&card), Some((2000, 1319)));
    }

    #[test]
    fn shortcuts_are_sorted_by_what_they_do() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (lists, more) = shortcut_lists(&root).unwrap_or_default();
        let under = |heading: &str| lists.split(&format!("### {heading}\n")).nth(1).and_then(|s| s.split("\n### ").next()).unwrap_or_default().to_string();
        assert!(under("Build").contains("| Hollow | `Ctrl+H` |"));
        assert!(under("Hide and lock").contains("| Hide Selected | `H` |"));
        assert!(under("While you grab something").contains("| Cancel a grab, turn or scale |"));
        assert_eq!(lists.matches("| Hollow |").count(), 1);
        for (g, _) in KEY_GROUPS {
            assert!(under(g).lines().count() > 5, "{g} is nearly empty");
        }
        assert!(FIXED_GROUPS.iter().all(|(_, g)| KEY_GROUPS.iter().any(|(k, _)| k == g)));
        assert!(more.contains("\n- Replace Materials\n") && more.contains("| Hide Selected | `H` | `Ctrl+Alt+I` | `H` |"));
    }

    #[test]
    fn changelog_lists_releases_newest_first() {
        let rel = |v: &str, date: Option<&str>, text: &str| Release { version: v.into(), date: date.map(Into::into), text: text.into() };
        let mut list = vec![
            rel("v0.4.8", None, "- Late.\n"),
            rel("v0.4.9", Some("2026-11-06"), "# MapCraft Update\n\n## Maps\n\n- **New Feature:** Fog, on `F`.\n"),
            rel("v0.4.10", None, "- Loose.\n"),
        ];
        list.sort_by_key(|r| std::cmp::Reverse(version_key(&r.version)));
        assert_eq!(list[0].version, "v0.4.10");
        let pages = vec![];
        let html = changelog(&list, &Ctx { root: Path::new("."), pages: &pages, repo: "https://github.com/o/r" });
        assert!(html.find("id=\"v0.4.10\"").unwrap_or(usize::MAX) < html.find("id=\"v0.4.9\"").unwrap_or(0));
        assert!(html.contains("<a href=\"#v0.4.9-maps\">Maps <span>1</span></a>"));
        assert!(html.contains(
            "<h3 id=\"v0.4.9-maps\">Maps</h3>\n<ul>\n<li class=\"change new\"><strong>New Feature:</strong> Fog, on <span class=\"keys\"><kbd>F</kbd></span>.</li>"
        ));
        assert!(html.contains("<time datetime=\"2026-11-06\">Nov 6, 2026</time>"));
        assert!(html.contains("https://github.com/o/r/releases/tag/v0.4.9"));
        assert!(!html.contains("MapCraft Update"));
        assert!(html.contains("id=\"v0.4.10\" open>\n<summary><h2>0.4.10</h2><span class=\"release-meta\">Not out yet<"));
        assert!(html.contains("id=\"v0.4.9\" open>") && html.contains("<b>Latest</b></span><small>Maps</small>"));
        assert!(html.contains("id=\"v0.4.8\">\n<summary><h2>0.4.8</h2><span class=\"release-meta\">Released with 0.4.9<"));
        assert_eq!(short_date("2026-13-01", true), "2026-13-01");
    }

    #[test]
    fn changes_show_the_picture_and_steps_they_link() {
        let text =
            "# Tools\n\n## Clip\n\nNo picture.\n\n## Measure it\n\n<a id=\"measure\"></a>\n\n1. Click, as in [Clip](#clip).\n\n![Two](img/m.webp)\n\nMore.\n";
        let pages = vec![ctx_page("docs/guide/tools.md", "guide/tools.html", text)];
        let notes = "- [Clip](https://mapcraft.site/guide/tools.html#clip) and [measure](https://mapcraft.site/guide/tools.html#measure).\n- See the [guide](https://mapcraft.site/guide/).\n";
        let list = [Release { version: "v1.0.0".into(), date: None, text: notes.into() }];
        let html = changelog(&list, &Ctx { root: Path::new("."), pages: &pages, repo: "r" });
        assert!(html.contains("<li class=\"change has-picture\">\n<p><a href=\"../guide/tools.html#clip\">Clip</a>"), "{html}");
        assert!(html.contains("<img src=\"../guide/img/m.webp\""), "{html}");
        assert!(html.contains("Click, as in <a href=\"../guide/tools.html#clip\">") && !html.contains("More.") && !html.contains("id=\"measure\""), "{html}");
        assert!(html.contains("<a href=\"../guide/tools.html#measure\">Measure it</a> in the User Guide"), "{html}");
        assert!(html.contains("<li class=\"change\">See the <a href=\"../guide/index.html\">"), "{html}");
    }

    #[test]
    fn link_previews_describe_the_page() {
        let text = "# Tools \"A\"\n\nPick `one`.\nThen use it.\n\n![A picture](img/a.webp)\n\n## Select\n\nClick.\n";
        assert_eq!(description(text), "Pick one. Then use it.");
        let html = preview(&ctx_page("docs/guide/tools.md", "guide/tools.html", text), "<img src=\"img/a.webp\" alt=\"\" width=\"8\" height=\"4\">");
        assert!(html.contains("og:image\" content=\"https://mapcraft.site/guide/img/a.webp\"") && html.contains("og:image:width\" content=\"8\""), "{html}");
        assert!(html.contains("og:url\" content=\"https://mapcraft.site/guide/tools.html\"") && html.contains("Tools &quot;A&quot;"), "{html}");
        let rel = |v: &str, text: &str| Release { version: v.into(), date: Some("2026-11-06".into()), text: text.into() };
        let list = [rel("v2.0.0", "## Maps\n\n- Faster.\n- **New Feature:** The [fog](https://mapcraft.site/x) rolls.\n"), rel("v1.0.0", "- Old.\n")];
        let html = changelog(&list, &Ctx { root: Path::new("."), pages: &[], repo: "r" });
        assert!(html.contains("<title>MapCraft 2.0.0 patch notes</title>") && html.contains("og:description\" content=\"The fog rolls. Faster.\""), "{html}");
        assert!(html.contains("canonical\" href=\"https://mapcraft.site/changelog/\"") && html.contains("https://mapcraft.site/assets/hero-cenote.webp"));
    }

    #[test]
    fn search_index_follows_page_anchors() {
        let text = "# Tools\n\nPick one.\n\n## Select\n\nClick \"it\".\n\n### `Q`\n\nPress it.\n\n## Select\n\nAgain.\n";
        let js = search_index(&[ctx_page("docs/guide/tools.md", "guide/tools.html", text)]);
        assert!(js.starts_with("window.MAPCRAFT_SEARCH=["));
        assert!(js.contains(r#"["Tools","User Guide","","guide/tools.html","Pick one."]"#));
        assert!(js.contains(r#"["Tools","User Guide","Select","guide/tools.html#select","Click \"it\"."]"#));
        assert!(js.contains(r#""guide/tools.html#section""#));
        assert!(js.contains(r#""guide/tools.html#select-2""#));
    }

    #[test]
    fn a_wide_picture_before_the_text_leads_its_block() {
        let text = "# T\n\n## Areas\n\n![Map](img/a.webp#wide)\n\n1. One\n2. Two\n";
        let p = ctx_page("docs/guide/t.md", "guide/t.html", text);
        let pages = vec![];
        let ctx = Ctx { root: Path::new("."), pages: &pages, repo: "r" };
        let (html, _) = markdown(text, &p, &ctx, true);
        let (lead, list, heading) = (html.find("block-lead").unwrap_or(0), html.find("<ol>").unwrap_or(0), html.find("<h2").unwrap_or(0));
        assert!(html.contains("class=\"block l2 has-lead\""));
        assert!(heading < lead && lead < list);
    }

    #[test]
    fn areas_place_pins_at_centers() {
        let html = areas("# comment\n0,0,100,50\n\n50,50,50,50\nbad\n", (100, 100));
        assert!(html.contains("data-n=\"1\" style=\"left:0.00%;top:0.00%;width:100.00%;height:50.00%\""));
        assert!(html.contains("aria-label=\"Show area 2\" style=\"left:clamp(14px,75.00%,100% - 14px);top:clamp(14px,75.00%,100% - 14px)\">2</button>"));
        assert!(!html.contains("data-n=\"3\""));
    }

    #[test]
    fn grouped_links_to_other_sections_join_the_sidebar() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let pages = collect(&root).unwrap_or_default();
        let guide: Vec<&Page> = pages.iter().filter(|p| p.section == "User Guide").collect();
        let tutorial = guide.iter().find(|p| p.link_only && p.out == "tutorial/index.html");
        assert_eq!(tutorial.map(|p| p.group.as_str()), Some("Look it up"));
        let install = guide.iter().find(|p| p.src == "docs/guide/installing.md");
        assert_eq!(install.map(|p| p.group.as_str()), Some("Look it up"));
        assert!(pages.iter().filter(|p| p.out == "tutorial/index.html" && !p.link_only).count() == 1);
    }

    /// Every link and picture in the docs leads to a file that exists, and to a heading in it.
    #[test]
    fn docs_links_land() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let pages = collect(&root).unwrap_or_default();
        let ctx = Ctx { root: &root, pages: &pages, repo: "r" };
        let headings = |src: &str| -> Option<String> {
            let p = pages.iter().find(|p| p.src == src && !p.link_only)?;
            Some(markdown(&p.text, p, &ctx, true).0)
        };
        let mut broken = Vec::new();
        for p in pages.iter().filter(|p| !p.link_only) {
            let dir = p.src.rsplit_once('/').map_or("", |(d, _)| d);
            let targets = Parser::new(&p.text).filter_map(|e| match e {
                Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) if !dest_url.contains("://") => Some(dest_url.to_string()),
                _ => None,
            });
            for t in targets {
                let (path, id) = t.split_once('#').unwrap_or((&t, ""));
                let src = if path.is_empty() { p.src.clone() } else { normalize(&format!("{dir}/{path}")).unwrap_or_default() };
                let lands = id.is_empty() || !src.ends_with(".md") || headings(&src).is_none_or(|h| h.contains(&format!(" id=\"{id}\"")));
                if !root.join(&src).exists() || !lands {
                    broken.push(format!("{}: {t}", p.src));
                }
            }
        }
        for r in releases(&root).unwrap_or_default() {
            for url in links(&r.text).into_iter().filter(|l| l.starts_with(SITE)) {
                let url = site_link(&url);
                let (path, id) = url.split_once('#').unwrap_or((&url, ""));
                let page = pages.iter().find(|p| !p.link_only && path.strip_prefix("../") == Some(p.out.as_str()));
                if !page.and_then(|p| headings(&p.src)).is_some_and(|h| id.is_empty() || h.contains(&format!(" id=\"{id}\""))) {
                    broken.push(format!("{}: {url}", r.version));
                }
            }
        }
        assert!(broken.is_empty(), "{broken:#?}");
    }

    #[test]
    fn links_resolve() {
        let pages = vec![page("docs/plugin-api.md".into(), "technical/plugin-api.html".into(), "For developers", String::new(), "# Plugin API".into())];
        let ctx = Ctx { root: Path::new("."), pages: &pages, repo: "https://github.com/o/r" };
        assert_eq!(link("../plugin-api.md#imports", "docs/guide/x.md", "guide/x.html", &ctx), "../technical/plugin-api.html#imports");
        assert_eq!(link("../wit/plugin.wit", "docs/plugin-api.md", "technical/plugin-api.html", &ctx), "https://github.com/o/r/blob/main/wit/plugin.wit");
        assert_eq!(link("https://x.y/z", "docs/README.md", "technical/index.html", &ctx), "https://x.y/z");
    }

    #[test]
    fn blocks_put_images_beside_text() {
        let text = "# T\n\nLede.\n\n## Step\n\nDo it.\n\n![Alt](img/a.webp)\n\n![Wide](img/b.webp#wide \"Cap\")\n\n### Sub\n\n> [!TIP]\n> Hint.\n";
        let p = ctx_page("docs/guide/t.md", "guide/t.html", text);
        let pages = vec![];
        let ctx = Ctx { root: Path::new("."), pages: &pages, repo: "r" };
        let (html, toc) = markdown(text, &p, &ctx, true);
        assert_eq!(toc.len(), 1);
        assert!(html.starts_with("<section class=\"intro l1\">"));
        assert!(html.contains("<section class=\"block l2 has-media\">"));
        assert!(html.contains("<div class=\"block-media\">\n<figure class=\"shot\"><a href=\"img/a.webp\">"));
        assert!(html.contains("<div class=\"block-wide\">\n<figure class=\"shot\"><a href=\"img/b.webp\">"));
        assert!(html.contains("<figcaption>Cap</figcaption>"));
        assert!(html.contains("<section class=\"block l3\">"));
        assert!(html.contains("markdown-alert-tip"));
        assert!(!html.contains("<p><img"));
    }
}
