//! HT-155: what a page's `<head>` says: `<title>`, `meta name=description`, og:title, og:description, og:image and
//! og:site_name, and its icons (`link rel=icon`, `shortcut icon`, `apple-touch-icon`). A small tolerant reader of tags,
//! not a browser: no script runs, nothing is fetched. Texts come out as plain text: entities decoded, white space
//! folded, trimmed, cut at `TEXT_CHARS` characters.

use super::{ICON_SIZE, TEXT_CHARS, URL_CHARS};
use url::Url;

/// What was read from a page's head; `icons` in the order to try them, `/favicon.ico` last.
#[derive(Debug, Default)]
pub(super) struct Head {
    pub title: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    pub image_url: Option<String>,
    pub icons: Vec<Url>,
}

/// At most this many icons are tried.
const MAX_ICONS: usize = 8;

/// The page's bytes as text: its BOM's encoding, else the charset its Content-Type (`header`) names, else the one a
/// `<meta>` near its start names, else UTF-8. What can't be decoded becomes U+FFFD.
pub(super) fn decode(bytes: &[u8], header: Option<&str>) -> String {
    let named = |label: &str| encoding_rs::Encoding::for_label(label.trim().as_bytes());
    let enc = header.and_then(named).or_else(|| meta_charset(bytes).and_then(|l| named(&l))).unwrap_or(encoding_rs::UTF_8);
    // A page can't really be UTF-16 when its own ASCII names it (as a browser reads it)
    let enc = if enc == encoding_rs::UTF_16LE || enc == encoding_rs::UTF_16BE { encoding_rs::UTF_8 } else { enc };
    enc.decode(bytes).0.into_owned()
}

/// The charset a `<meta charset=…>` or `<meta http-equiv=content-type content="…; charset=…">` in the first 4 KB names.
fn meta_charset(bytes: &[u8]) -> Option<String> {
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_ascii_lowercase();
    let mut rest = start.as_str();
    while let Some(i) = rest.find("<meta") {
        rest = &rest[i + 5..];
        let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
        let value = tag.find("charset").and_then(|j| tag[j + 7..].trim_start().strip_prefix('='));
        if let Some(v) = value {
            let v = v.trim_start().trim_start_matches(['"', '\'']);
            let label: String = v.chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.')).collect();
            if !label.is_empty() {
                return Some(label);
            }
        }
    }
    None
}

/// One `<meta>` or `<link>`'s attributes, names in lower case, values with their entities decoded.
type Attrs = Vec<(String, String)>;

fn attr<'a>(attrs: &'a Attrs, name: &str) -> Option<&'a str> {
    attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

/// Reads the head of `html`, the page at `page`: its texts, its og:image as an absolute address, and its icons as
/// absolute addresses (relative ones against its `<base href>`, else the page).
pub(super) fn parse(html: &str, page: &Url) -> Head {
    let mut title_tag: Option<String> = None;
    let mut metas: Vec<Attrs> = vec![];
    let mut links: Vec<Attrs> = vec![];
    let mut base: Option<String> = None;
    let s = html;
    let mut i = 0;
    while let Some(lt) = s[i..].find('<').map(|p| i + p) {
        let rest = &s[lt..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            i = comment.find("-->").map_or(s.len(), |e| lt + 4 + e + 3);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") || rest.starts_with("</") {
            i = rest.find('>').map_or(s.len(), |e| lt + e + 1);
            continue;
        }
        let name_len = rest[1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == ':')).unwrap_or(rest.len() - 1);
        if name_len == 0 {
            i = lt + 1;
            continue;
        }
        let name = rest[1..1 + name_len].to_ascii_lowercase();
        let (attrs, after) = attributes(s, lt + 1 + name_len);
        i = after;
        match name.as_str() {
            "title" => {
                let end = find_ci(&s[i..], "</title").map_or(s.len(), |e| i + e);
                if title_tag.is_none() {
                    title_tag = Some(s[i..end].to_string());
                }
                i = end;
            }
            // raw text: their contents aren't tags
            "script" | "style" | "template" | "textarea" | "xmp" => {
                let close = format!("</{name}");
                i = find_ci(&s[i..], &close).map_or(s.len(), |e| i + e);
            }
            "meta" => metas.push(attrs),
            "link" => links.push(attrs),
            "base" if base.is_none() => base = attr(&attrs, "href").map(str::to_string),
            _ => {}
        }
    }
    // The first of each meta (property, or name as some pages write og tags)
    let meta = |key: &str| {
        metas.iter().find_map(|m| {
            let k = attr(m, "property").or_else(|| attr(m, "name"))?;
            k.trim().eq_ignore_ascii_case(key).then(|| attr(m, "content")).flatten().and_then(text)
        })
    };
    let base = base.and_then(|b| page.join(b.trim()).ok()).filter(|b| matches!(b.scheme(), "http" | "https")).unwrap_or_else(|| page.clone());
    let image_url = ["og:image", "og:image:secure_url", "og:image:url"].iter().find_map(|k| {
        metas.iter().find_map(|m| {
            let key = attr(m, "property").or_else(|| attr(m, "name"))?;
            if !key.trim().eq_ignore_ascii_case(k) {
                return None;
            }
            absolute(&base, attr(m, "content")?).map(|u| u.to_string()).filter(|u| u.chars().count() <= URL_CHARS)
        })
    });
    Head {
        title: meta("og:title").or_else(|| title_tag.as_deref().and_then(text)),
        description: meta("og:description").or_else(|| meta("description")),
        site_name: meta("og:site_name"),
        image_url,
        icons: icons(&links, &base, page),
    }
}

/// The attributes of the tag whose name ends at `from`, and where the text after the tag starts.
fn attributes(s: &str, from: usize) -> (Attrs, usize) {
    let b = s.as_bytes();
    let mut i = from;
    let mut out: Attrs = vec![];
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        if i >= b.len() {
            return (out, b.len());
        }
        if b[i] == b'>' {
            return (out, i + 1);
        }
        let start = i;
        while i < b.len() && !(b[i].is_ascii_whitespace() || matches!(b[i], b'=' | b'>' | b'/')) {
            i += 1;
        }
        let name = s[start..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                let end = s[i + 1..].find(q as char).map_or(s.len(), |e| i + 1 + e);
                value = s[i + 1..end].to_string();
                i = (end + 1).min(b.len());
            } else {
                let start = i;
                while i < b.len() && !(b[i].is_ascii_whitespace() || b[i] == b'>') {
                    i += 1;
                }
                value = s[start..i].to_string();
            }
        }
        if !name.is_empty() && out.len() < 64 {
            out.push((name, entities(&value)));
        }
    }
}

/// Where `needle` (ASCII, lower case) starts in `hay`, in any case.
fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    hay.as_bytes().windows(needle.len()).position(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
}

/// `href` against `base`, when that is an http(s) address.
fn absolute(base: &Url, href: &str) -> Option<Url> {
    let u = base.join(href.trim()).ok()?;
    matches!(u.scheme(), "http" | "https").then_some(u)
}

/// The icons to try: each `link rel` with the token icon (icon, shortcut icon) or apple-touch-icon(-precomposed), the size
/// nearest to 64 px first (a larger one before a smaller one as near), then `/favicon.ico`. Each address once.
fn icons(links: &[Attrs], base: &Url, page: &Url) -> Vec<Url> {
    let mut found: Vec<(u32, u32, Url)> = vec![];
    for l in links {
        let rel = attr(l, "rel").unwrap_or_default().to_ascii_lowercase();
        let tokens: Vec<&str> = rel.split_ascii_whitespace().collect();
        let apple = tokens.iter().any(|t| *t == "apple-touch-icon" || *t == "apple-touch-icon-precomposed");
        if !(apple || tokens.contains(&"icon")) {
            continue;
        }
        let Some(url) = attr(l, "href").and_then(|h| absolute(base, h)) else { continue };
        let svg = attr(l, "type").is_some_and(|t| t.to_ascii_lowercase().contains("svg")) || url.path().to_ascii_lowercase().ends_with(".svg");
        let size = icon_size(attr(l, "sizes"), svg, apple);
        found.push((size.abs_diff(ICON_SIZE), u32::MAX - size, url));
    }
    // sort_by_key is stable: as near and as large, the page's order
    found.sort_by_key(|(near, large, _)| (*near, *large));
    let mut out: Vec<Url> = vec![];
    for (_, _, url) in found {
        if !out.contains(&url) {
            out.push(url);
        }
    }
    out.truncate(MAX_ICONS - 1);
    if let Ok(ico) = page.join("/favicon.ico")
        && !out.contains(&ico)
    {
        out.push(ico);
    }
    out
}

/// An icon's size in px, as `sizes` says it (of several, the one nearest to 64; "any" scales: 64); without it, an SVG
/// scales (64), an apple-touch-icon is 180 and another icon 32.
fn icon_size(sizes: Option<&str>, svg: bool, apple: bool) -> u32 {
    let given = sizes.unwrap_or_default().split_ascii_whitespace().filter_map(|t| {
        let t = t.to_ascii_lowercase();
        if t == "any" {
            return Some(ICON_SIZE);
        }
        let (w, h) = t.split_once('x')?;
        Some(w.parse::<u32>().ok()?.max(h.parse::<u32>().ok()?))
    });
    given.min_by_key(|s| (s.abs_diff(ICON_SIZE), u32::MAX - s)).unwrap_or(if svg { ICON_SIZE } else if apple { 180 } else { 32 })
}

/// A text from the page as plain text: entities decoded, control characters dropped, white space folded to one space,
/// trimmed, at most `TEXT_CHARS` characters; None when nothing is left.
pub(super) fn text(raw: &str) -> Option<String> {
    let decoded = entities(raw);
    let mut out = String::with_capacity(decoded.len().min(TEXT_CHARS * 4));
    let mut n = 0;
    let mut space = false;
    for c in decoded.chars() {
        if c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if c.is_control() || matches!(c, '\u{200B}' | '\u{FEFF}') {
            continue;
        }
        if space {
            if n + 1 >= TEXT_CHARS {
                break;
            }
            out.push(' ');
            n += 1;
            space = false;
        }
        out.push(c);
        n += 1;
        if n >= TEXT_CHARS {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

/// `s` with its character references decoded: numeric ones (&#38; &#x26;) and the usual named ones. One that isn't known
/// stays as it is.
pub(super) fn entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let end = rest[1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '#')).map(|e| e + 1);
        let decoded = match end {
            Some(e) if rest[e..].starts_with(';') => reference(&rest[1..e]).map(|c| (c, e + 1)),
            _ => None,
        };
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The character `&name;` stands for.
fn reference(name: &str) -> Option<char> {
    if let Some(num) = name.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse::<u32>().ok()?,
        };
        return Some(char::from_u32(code).filter(|c| *c != '\0').unwrap_or('\u{FFFD}'));
    }
    let c = match name {
        "amp" | "AMP" => '&',
        "lt" | "LT" => '<',
        "gt" | "GT" => '>',
        "quot" | "QUOT" => '"',
        "apos" => '\'',
        "nbsp" => '\u{A0}',
        "ensp" => '\u{2002}',
        "emsp" => '\u{2003}',
        "thinsp" => '\u{2009}',
        "zwnj" => '\u{200C}',
        "zwj" => '\u{200D}',
        "shy" => '\u{AD}',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "lsquo" => '‘',
        "rsquo" => '’',
        "sbquo" => '‚',
        "ldquo" => '“',
        "rdquo" => '”',
        "bdquo" => '„',
        "laquo" => '«',
        "raquo" => '»',
        "lsaquo" => '‹',
        "rsaquo" => '›',
        "bull" => '•',
        "middot" => '·',
        "dagger" => '†',
        "Dagger" => '‡',
        "prime" => '′',
        "Prime" => '″',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "euro" => '€',
        "pound" => '£',
        "yen" => '¥',
        "cent" => '¢',
        "curren" => '¤',
        "sect" => '§',
        "para" => '¶',
        "deg" => '°',
        "plusmn" => '±',
        "times" => '×',
        "divide" => '÷',
        "frac12" => '½',
        "frac14" => '¼',
        "frac34" => '¾',
        "sup1" => '¹',
        "sup2" => '²',
        "sup3" => '³',
        "micro" => 'µ',
        "iexcl" => '¡',
        "iquest" => '¿',
        "ordf" => 'ª',
        "ordm" => 'º',
        "larr" => '←',
        "rarr" => '→',
        "uarr" => '↑',
        "darr" => '↓',
        "harr" => '↔',
        "hearts" => '♥',
        "star" => '☆',
        "check" => '✓',
        "Agrave" => 'À',
        "Aacute" => 'Á',
        "Acirc" => 'Â',
        "Atilde" => 'Ã',
        "Auml" => 'Ä',
        "Aring" => 'Å',
        "AElig" => 'Æ',
        "Ccedil" => 'Ç',
        "Egrave" => 'È',
        "Eacute" => 'É',
        "Ecirc" => 'Ê',
        "Euml" => 'Ë',
        "Igrave" => 'Ì',
        "Iacute" => 'Í',
        "Icirc" => 'Î',
        "Iuml" => 'Ï',
        "ETH" => 'Ð',
        "Ntilde" => 'Ñ',
        "Ograve" => 'Ò',
        "Oacute" => 'Ó',
        "Ocirc" => 'Ô',
        "Otilde" => 'Õ',
        "Ouml" => 'Ö',
        "Oslash" => 'Ø',
        "Ugrave" => 'Ù',
        "Uacute" => 'Ú',
        "Ucirc" => 'Û',
        "Uuml" => 'Ü',
        "Yacute" => 'Ý',
        "THORN" => 'Þ',
        "szlig" => 'ß',
        "agrave" => 'à',
        "aacute" => 'á',
        "acirc" => 'â',
        "atilde" => 'ã',
        "auml" => 'ä',
        "aring" => 'å',
        "aelig" => 'æ',
        "ccedil" => 'ç',
        "egrave" => 'è',
        "eacute" => 'é',
        "ecirc" => 'ê',
        "euml" => 'ë',
        "igrave" => 'ì',
        "iacute" => 'í',
        "icirc" => 'î',
        "iuml" => 'ï',
        "eth" => 'ð',
        "ntilde" => 'ñ',
        "ograve" => 'ò',
        "oacute" => 'ó',
        "ocirc" => 'ô',
        "otilde" => 'õ',
        "ouml" => 'ö',
        "oslash" => 'ø',
        "ugrave" => 'ù',
        "uacute" => 'ú',
        "ucirc" => 'û',
        "uuml" => 'ü',
        "yacute" => 'ý',
        "thorn" => 'þ',
        "yuml" => 'ÿ',
        "OElig" => 'Œ',
        "oelig" => 'œ',
        "Scaron" => 'Š',
        "scaron" => 'š',
        "Yuml" => 'Ÿ',
        "Zcaron" => 'Ž',
        "zcaron" => 'ž',
        _ => return None,
    };
    Some(c)
}
