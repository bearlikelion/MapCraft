//! A `.vmt` resolved as CS:S does at dxlevel 95 with HDR: patches, the DX9 fallback block and conditionals, as SourceGD's `material_def`.

use std::collections::HashMap;

const MAX_DEPTH: usize = 64;
const MAX_PATCHES: usize = 10;
/// Blocks that override the shader's own values, most specific first.
const CONDITIONAL_BLOCKS: [&str; 7] = [">=dx90_20b", ">=dx90", ">dx90", "hdr_dx9", "hdr", "srgb", "dx9"];
/// Shaders whose DX9 version is a fallback with its own name and block.
const DX9_FALLBACKS: [(&str, &str); 13] = [
    ("worldvertextransition", "worldvertextransition_dx9"),
    ("water", "water_dx90"),
    ("refract", "refract_dx90"),
    ("sky", "sky_hdr_dx9"),
    ("sprite", "sprite_dx9"),
    ("cable", "cable_dx9"),
    ("modulate", "modulate_dx9"),
    ("decalmodulate", "decalmodulate_dx9"),
    ("monitorscreen", "monitorscreen_dx9"),
    ("eyes", "eyes_dx9"),
    ("teeth", "teeth_dx9"),
    ("lightmappedreflective", "lightmappedreflective_dx90"),
    ("decalbasetimeslightmapalphablendselfillum", "decalbasetimeslightmapalphablendselfillum_dx9"),
];
/// Names a VMT may give the DX9 version of a shader directly.
const DX9_SUFFIXES: [&str; 3] = ["_hdr_dx9", "_dx90", "_dx9"];

/// A KeyValues entry: a value, or a block of entries.
#[derive(Clone, Debug, Default)]
struct Entry {
    key: String,
    value: String,
    block: Option<Vec<Entry>>,
}

fn find<'a>(entries: &'a [Entry], key: &str) -> Option<&'a Entry> {
    entries.iter().find(|e| e.key.eq_ignore_ascii_case(key))
}

fn find_block<'a>(entries: &'a [Entry], key: &str) -> Option<&'a [Entry]> {
    find(entries, key)?.block.as_deref()
}

fn set(entries: &mut Vec<Entry>, key: &str, value: &str) {
    match entries.iter_mut().find(|e| e.key.eq_ignore_ascii_case(key)) {
        Some(e) => (e.value, e.block) = (value.to_string(), None),
        None => entries.push(Entry { key: key.to_string(), value: value.to_string(), block: None }),
    }
}

enum Token<'a> {
    Text(&'a str),
    Open,
    Close,
    /// A platform condition such as `[$WIN32]`, without its brackets.
    Condition(&'a str),
}

struct Tokens<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        loop {
            let rest = self.text.get(self.at..)?;
            let trimmed = rest.trim_start();
            self.at += rest.len() - trimmed.len();
            match trimmed.strip_prefix("//") {
                Some(comment) => self.at += 2 + comment.find('\n').unwrap_or(comment.len()),
                None => break,
            }
        }
        let rest = self.text.get(self.at..)?;
        let (token, used) = match rest.chars().next()? {
            '{' => (Token::Open, 1),
            '}' => (Token::Close, 1),
            '[' => {
                let end = rest.find([']', '\n']).unwrap_or(rest.len());
                (Token::Condition(rest.get(1..end).unwrap_or_default()), if rest.get(end..).is_some_and(|r| r.starts_with(']')) { end + 1 } else { end })
            }
            '"' => {
                let inner = rest.get(1..).unwrap_or_default();
                let end = inner.find('"').unwrap_or(inner.len());
                (Token::Text(inner.get(..end).unwrap_or_default()), end + 2)
            }
            _ => {
                let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '"' | '{' | '}')).unwrap_or(rest.len());
                (Token::Text(rest.get(..end).unwrap_or_default()), end)
            }
        };
        self.at += used;
        Some(token)
    }
}

impl<'a> Tokens<'a> {
    fn peek_condition(&mut self) -> Option<&'a str> {
        let saved = self.at;
        match self.next() {
            Some(Token::Condition(c)) => Some(c),
            _ => {
                self.at = saved;
                None
            }
        }
    }
}

/// Whether the Windows PC client keeps an entry with this condition.
fn condition_holds(condition: &str) -> bool {
    let condition = condition.trim_start_matches([' ', '\t']);
    let (negate, symbol) = condition.strip_prefix('!').map_or((false, condition), |s| (true, s));
    ["$win32", "$windows", "$win64"].iter().any(|s| symbol.eq_ignore_ascii_case(s)) != negate
}

/// Reads entries into `out` up to the block's end; false when the text ends badly, keeping what was read.
fn parse_block(tokens: &mut Tokens, out: &mut Vec<Entry>, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    loop {
        let key = match tokens.next() {
            None => return depth == 0,
            Some(Token::Close) => return depth > 0,
            Some(Token::Text(key)) => key,
            Some(_) => continue,
        };
        let mut entry = Entry { key: key.to_string(), ..Entry::default() };
        let value = match tokens.next() {
            Some(Token::Condition(_)) => tokens.next(),
            other => other,
        };
        match value {
            Some(Token::Open) => {
                let mut children = Vec::new();
                let closed = parse_block(tokens, &mut children, depth + 1);
                entry.block = Some(children);
                if !closed {
                    out.push(entry);
                    return false;
                }
            }
            Some(Token::Text(value)) => entry.value = value.to_string(),
            Some(Token::Close) => return depth > 0,
            _ => return depth == 0,
        }
        if tokens.peek_condition().is_none_or(condition_holds) {
            out.push(entry);
        }
    }
}

/// The file's first block: its shader, or `patch`.
fn first_block(text: &str) -> Option<Entry> {
    let mut entries = Vec::new();
    parse_block(&mut Tokens { text: text.trim_start_matches('\u{feff}'), at: 0 }, &mut entries, 0);
    entries.into_iter().find(|e| e.block.is_some())
}

/// Lowercase with forward slashes, as Source compares file names.
fn file_path(path: &str) -> String {
    let path = path.to_ascii_lowercase().replace('\\', "/");
    let mut path = path.as_str();
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    let mut out = String::with_capacity(path.len());
    for c in path.trim_start_matches('/').chars() {
        if c != '/' || !out.ends_with('/') {
            out.push(c);
        }
    }
    out
}

/// Follows `patch` files to the material they change; deeper files' `insert` and `replace` values win, then apply once.
fn expand_patches(mut root: Entry, read: &dyn Fn(&str) -> Option<String>) -> Option<Entry> {
    let (mut insert, mut replace) = (Vec::new(), Vec::new());
    let mut patched = false;
    for _ in 0..MAX_PATCHES {
        if !root.key.eq_ignore_ascii_case("patch") {
            break;
        }
        patched = true;
        let entries = root.block.as_deref().unwrap_or_default();
        for (section, into) in [("insert", &mut insert), ("replace", &mut replace)] {
            for e in find_block(entries, section).unwrap_or_default().iter().filter(|e| e.block.is_none()) {
                set(into, &e.key, &e.value);
            }
        }
        let include = find(entries, "include").filter(|e| e.block.is_none() && !e.value.is_empty())?;
        root = first_block(&read(&file_path(&include.value))?)?;
    }
    if patched {
        let entries = root.block.get_or_insert_default();
        for e in &insert {
            set(entries, &e.key, &e.value);
        }
        for e in &replace {
            if find(entries, &e.key).is_some() {
                set(entries, &e.key, &e.value);
            }
        }
    }
    Some(root)
}

/// A `condition?$name` key as the PC DX9 client with HDR reads it: the name, whether it had a condition, and whether to skip it.
fn conditional(key: &str) -> (&str, bool, bool) {
    let Some((condition, name)) = key.split_once('?').filter(|(c, _)| !c.is_empty()) else { return (key, false, false) };
    let (negate, condition) = condition.strip_prefix('!').map_or((false, condition), |c| (true, c));
    let active = ["hdr", "srgb", "srgb_pc"].iter().any(|c| condition.eq_ignore_ascii_case(c));
    (name, true, active == negate)
}

fn collect(entries: &[Entry], params: &mut HashMap<String, String>) {
    for e in entries.iter().filter(|e| e.block.is_none()) {
        let (name, conditional, skip) = conditional(&e.key);
        let name = name.to_ascii_lowercase();
        if !skip && (conditional || !params.contains_key(&name)) {
            params.insert(name, e.value.clone());
        }
    }
}

/// A number as C's `atof` reads it: the longest numeric start of the text, else 0.
pub fn number(text: &str) -> f64 {
    let text = text.trim_start();
    let mut end = 0;
    let (mut dot, mut exponent, mut digits) = (false, false, false);
    for (i, c) in text.char_indices() {
        let ok = match c {
            '0'..='9' => {
                digits = true;
                true
            }
            '+' | '-' => i == 0 || text.get(..i).is_some_and(|p| p.ends_with(['e', 'E'])),
            '.' if !dot && !exponent => {
                dot = true;
                true
            }
            'e' | 'E' if digits && !exponent => {
                exponent = true;
                true
            }
            _ => false,
        };
        if !ok {
            break;
        }
        end = i + c.len_utf8();
    }
    let mut prefix = text.get(..end).unwrap_or_default();
    // An exponent with no digits is not part of the number.
    while !prefix.is_empty() {
        if let Ok(n) = prefix.parse::<f64>() {
            return if n.is_finite() { n } else { 0.0 };
        }
        prefix = prefix.get(..prefix.len() - 1).unwrap_or_default();
    }
    0.0
}

/// A material as the game draws it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Material {
    /// Lowercase, without a DX9 fallback's suffix: `water` for `Water_DX90`.
    pub shader: String,
    params: HashMap<String, String>,
    /// Each proxy's lowercase name and values by lowercase key.
    pub proxies: Vec<(String, HashMap<String, String>)>,
}

impl Material {
    /// The value of a `$parameter`, named in lowercase; empty when unset.
    pub fn param(&self, key: &str) -> &str {
        self.params.get(key).map_or("", String::as_str)
    }

    pub fn has(&self, key: &str) -> bool {
        self.params.contains_key(key)
    }

    pub fn number(&self, key: &str) -> f64 {
        number(self.param(key))
    }

    /// A color: `[r g b]` in floats, `{r g b}` in bytes or one number for all three; white when unset.
    pub fn color(&self, key: &str) -> [f64; 3] {
        let value = self.param(key);
        let scale = if value.contains('{') { 1.0 / 255.0 } else { 1.0 };
        let mut parts = value.split(|c: char| c.is_whitespace() || "[]{}".contains(c)).filter(|p| !p.is_empty()).map(number);
        match (parts.next(), parts.next(), parts.next()) {
            (Some(r), Some(g), Some(b)) => [r * scale, g * scale, b * scale],
            (Some(all), ..) => [all; 3],
            _ => [1.0; 3],
        }
    }

    /// Whether a flag is set: material ints and floats both read through `atof`, so `1` and `1.0` are.
    pub fn flag(&self, key: &str) -> bool {
        self.number(key) != 0.0
    }

    /// A proxy value: a number, or the name of the material parameter holding it.
    pub fn proxy_number(&self, proxy: &HashMap<String, String>, key: &str, fallback: f64) -> f64 {
        let value = proxy.get(key).map_or("", String::as_str);
        let value = if value.starts_with('$') { self.param(&value.to_ascii_lowercase()) } else { value };
        if value.is_empty() { fallback } else { number(value) }
    }
}

/// The material named `name`, such as `nature/water`, from `.vmt` text `read` finds by lowercase path.
pub fn load(name: &str, read: &dyn Fn(&str) -> Option<String>) -> Option<Material> {
    let mut path = file_path(name);
    if !path.starts_with("materials/") {
        path.insert_str(0, "materials/");
    }
    if !path.ends_with(".vmt") {
        path.push_str(".vmt");
    }
    // BSP names lose a `materials/` prefix that Source keeps, so some maps ship `materials/materials/`.
    let text = read(&path).or_else(|| read(&format!("materials/{path}")))?;
    let root = expand_patches(first_block(&text)?, read)?;
    let entries = root.block.as_deref().unwrap_or_default();
    let shader = root.key.to_ascii_lowercase();
    let named = CONDITIONAL_BLOCKS.iter().find_map(|suffix| find_block(entries, suffix).or_else(|| find_block(entries, &format!("{shader}_{suffix}"))));
    let fallback = DX9_FALLBACKS.iter().find(|(s, _)| *s == shader).and_then(|(_, block)| find_block(entries, block));
    let overrides = named.or(fallback);
    let mut params = HashMap::new();
    collect(overrides.unwrap_or_default(), &mut params);
    collect(entries, &mut params);
    let proxies = overrides.and_then(|o| find(o, "proxies")).or_else(|| find(entries, "proxies")).and_then(|p| p.block.as_deref()).unwrap_or_default();
    let proxies = proxies
        .iter()
        .filter_map(|p| Some((p.key.to_ascii_lowercase(), p.block.as_ref()?)))
        .map(|(name, values)| (name, values.iter().filter(|v| v.block.is_none()).map(|v| (v.key.to_ascii_lowercase(), v.value.clone())).collect()))
        .collect();
    let shader = DX9_SUFFIXES.iter().find_map(|s| shader.strip_suffix(s)).unwrap_or(&shader).to_string();
    Some(Material { shader, params, proxies })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |path| map.get(path).cloned()
    }

    const WATER: &str = "\"Water\"\n{\n\t\"%tooltexture\" \"dev/water_normal\"\n\t\"$abovewater\" 1\n\t//\"$refracttint\" \"[.7 .7 .2]\"\n\t\"$reflectamount\" \".3\"\n\t\"Water_DX90\"\n\t{\n\t\t\"$reflecttexture\" \"_rt_WaterReflection\"\n\t\t\"$refractamount\" \"1\"\n\t}\n\t\"Water_DX81\"\n\t{\n\t\t\"$refractamount\" \".2\"\n\t}\n\t\"$normalmap\" \"dev/water_normal\"\n\t\"$envmap\" \"env_cubemap\"\n\t\"$fogcolor\" \"[.05 .05 0]\"\n\t\"$fogend\" 400\n\t\"Proxies\"\n\t{\n\t\t\"AnimatedTexture\"\n\t\t{\n\t\t\t\"animatedtexturevar\" \"$normalmap\"\n\t\t\t\"animatedtextureframerate\" 16.00\n\t\t}\n\t\t\"WaterLOD\"\n\t\t{\n\t\t}\n\t}\n}\n";

    #[test]
    fn a_patched_water_material_resolves_as_sourcegd_resolves_it() {
        let read = files(&[
            ("materials/surfivory/water_ivory.vmt", WATER),
            (
                "materials/maps/surf_x/surfivory/water_ivory_623_10560_672.vmt",
                "\"patch\"\n{\n\t\"include\"\t\"materials/SURFIVORY/WATER_IVORY.vmt\"\n\t\"replace\"\n\t{\n\t\t\"$envmap\"\t\"maps/surf_x/c623_10560_672\"\n\t\t\"$missing\" \"1\"\n\t\t\"Proxies\"\n\t\t{\n\t\t}\n\t}\n}\n",
            ),
            (
                "materials/maps/surf_x/maps/surf_x/surfivory/water_ivory_623_10560_672_depth_416.vmt",
                "patch { include \"materials/maps/surf_x/surfivory/water_ivory_623_10560_672.vmt\" insert { \"$waterdepth\" \"416\" } }",
            ),
        ]);
        let m = load("maps/surf_x/maps/surf_x/surfivory/water_ivory_623_10560_672_depth_416", &read).unwrap();
        assert_eq!(m.shader, "water");
        assert_eq!(m.param("$envmap"), "maps/surf_x/c623_10560_672", "replace changes a value the material has");
        assert!(!m.has("$missing"), "replace adds nothing");
        assert_eq!(m.param("$waterdepth"), "416", "insert adds");
        assert_eq!((m.param("$refractamount"), m.param("$reflecttexture")), ("1", "_rt_WaterReflection"), "the DX9 block wins over DX8's");
        assert_eq!((m.number("$reflectamount"), m.number("$fogend"), m.number("$fogstart")), (0.3, 400.0, 0.0));
        assert!(m.flag("$abovewater") && !m.has("$refracttint") && m.has("%tooltexture"), "a commented line is not read");
        let names: Vec<&str> = m.proxies.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(names, ["animatedtexture", "waterlod"], "a patch's empty Proxies block replaces nothing");
        assert_eq!(m.proxy_number(&m.proxies[0].1, "animatedtextureframerate", 15.0), 16.0);
        assert_eq!(m.proxy_number(&HashMap::from([("rate".to_string(), "$FogEnd".to_string())]), "rate", 1.0), 400.0);
        assert_eq!(load("surfivory/missing", &read), None);
        assert_eq!(load("a", &files(&[("materials/a.vmt", "patch { include materials/gone.vmt }")])), None);
    }

    #[test]
    fn conditions_and_shader_names_read_as_the_pc_client_reads_them() {
        let read = files(&[
            ("materials/a.vmt", "Refract_DX90 { $x 1 [$X360] $x 2 [$WIN32] hdr?$y 3 !hdr?$y 4 $y 5 !srgb?$z 6 $normalmap a/b [!$win32] }"),
            ("materials/materials/b.vmt", "\u{feff}LightmappedGeneric { $basetexture b >=DX90 { $basetexture c } }"),
            ("materials/loop.vmt", "patch { include materials/loop.vmt }"),
            ("materials/open.vmt", "Water { $a 1 Proxies { TextureScroll { texturescrollvar $bumptransform"),
        ]);
        let a = load("A", &read).unwrap();
        assert_eq!((a.shader.as_str(), a.param("$x"), a.param("$y"), a.has("$z"), a.has("$normalmap")), ("refract", "2", "3", false, false));
        assert_eq!(load("b", &read).unwrap().param("$basetexture"), "c");
        assert_eq!(load("loop", &read).map(|m| m.shader), Some("patch".to_string()), "a patch that includes itself ends");
        let open = load("open", &read).unwrap();
        assert_eq!((open.param("$a"), open.proxies.len()), ("1", 1), "a file cut short keeps what it had");
    }

    #[test]
    fn numbers_read_as_atof_reads_them() {
        for (text, n) in
            [(".3", 0.3), ("16.00", 16.0), ("", 0.0), ("abc", 0.0), (" 2 3", 2.0), ("-1e2x", -100.0), ("1e", 1.0), ("5.", 5.0), ("1.2.3", 1.2), ("nan", 0.0)]
        {
            assert_eq!(number(text), n, "{text:?}");
        }
    }
}
