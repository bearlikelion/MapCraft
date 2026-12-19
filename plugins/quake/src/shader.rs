//! Quake 3 shaders and the materials a game's files offer: every shader and picture under `textures/`,
//! named without that folder and without an extension, as `.map` files name them.

use std::collections::{BTreeMap, BTreeSet};

use crate::image;
use crate::pk3::Game;
use crate::wad::{Files, Picture};

const PICTURES: [&str; 3] = ["tga", "jpg", "jpeg"];
const TEXTURES: &str = "textures/";

/// The pictures a shader can show: the one the level editor shows, and the first its stages draw.
#[derive(Default, Debug, PartialEq)]
pub struct Shader {
    pub editor: Option<String>,
    pub stage: Option<String>,
    /// Every stage adds its light to what is behind, as glows and energy beams do.
    pub additive: bool,
}

/// Shader script tokens: words, quoted strings and braces, without `//` and `/* */` comments.
fn tokens(text: &str) -> Vec<&str> {
    let (bytes, mut out, mut at) = (text.as_bytes(), Vec::new(), 0usize);
    while let Some(&b) = bytes.get(at) {
        let rest = bytes.get(at..).unwrap_or_default();
        if b.is_ascii_whitespace() {
            at += 1;
        } else if rest.starts_with(b"//") {
            at += rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
        } else if rest.starts_with(b"/*") {
            at += rest.windows(2).position(|w| w == b"*/").map_or(rest.len(), |n| n + 2);
        } else if b == b'{' || b == b'}' {
            out.push(text.get(at..at + 1).unwrap_or_default());
            at += 1;
        } else if b == b'"' {
            let len = rest.iter().skip(1).position(|&c| c == b'"').unwrap_or(rest.len().saturating_sub(1));
            out.push(text.get(at + 1..at + 1 + len).unwrap_or_default());
            at += len + 2;
        } else {
            let len = rest.iter().position(|c| c.is_ascii_whitespace() || *c == b'{' || *c == b'}').unwrap_or(rest.len());
            out.push(text.get(at..at + len).unwrap_or_default());
            at += len;
        }
    }
    out
}

/// Adds the shaders in one script by lowercase name; a name already there keeps its first definition.
pub fn parse(text: &str, shaders: &mut BTreeMap<String, Shader>) {
    let tokens = tokens(text);
    let mut i = 0;
    while let Some(&name) = tokens.get(i) {
        i += 1;
        if tokens.get(i) != Some(&"{") || name == "{" || name == "}" {
            continue;
        }
        i += 1;
        let (mut depth, mut shader, mut stages, mut added) = (1, Shader::default(), 0, 0);
        while depth > 0 {
            let Some(&t) = tokens.get(i) else { break };
            i += 1;
            let path = |at: usize| tokens.get(at).filter(|p| !p.starts_with(['$', '*'])).map(|p| p.replace('\\', "/").to_ascii_lowercase());
            match t.to_ascii_lowercase().as_str() {
                "{" => {
                    depth += 1;
                    stages += usize::from(depth == 2);
                }
                "}" => depth -= 1,
                "qer_editorimage" if depth == 1 => shader.editor = shader.editor.take().or_else(|| path(i)),
                "map" | "clampmap" if depth == 2 => shader.stage = shader.stage.take().or_else(|| path(i)),
                "animmap" if depth == 2 => shader.stage = shader.stage.take().or_else(|| path(i + 1)),
                "blendfunc" if depth == 2 => {
                    let word = |at: usize| tokens.get(at).map(|w| w.to_ascii_lowercase());
                    let add = word(i).as_deref() == Some("add") || (word(i).as_deref() == Some("gl_one") && word(i + 1).as_deref() == Some("gl_one"));
                    added += usize::from(add);
                }
                _ => {}
            }
        }
        shader.additive = stages > 0 && added == stages;
        shaders.entry(name.replace('\\', "/").to_ascii_lowercase()).or_insert(shader);
    }
}

/// A path without its picture extension; other dots, as in `border_ceil39.blend`, are part of the name.
fn stem(path: &str) -> &str {
    path.rsplit_once('.').filter(|(_, e)| PICTURES.contains(e)).map_or(path, |(s, _)| s)
}

/// The game's files and shaders.
pub struct Textures {
    pub game: Game,
    pub shaders: BTreeMap<String, Shader>,
}

impl Textures {
    pub fn open(files: &dyn Files) -> Self {
        let game = Game::open(files, &["tga", "jpg", "jpeg", "shader", "md3"]);
        let mut shaders = BTreeMap::new();
        for script in game.list("scripts/", &["shader"]) {
            if let Some(text) = game.read(files, &script) {
                parse(&String::from_utf8_lossy(&text), &mut shaders);
            }
        }
        Textures { game, shaders }
    }

    /// Every material: shaders and pictures under `textures/`.
    pub fn names(&self) -> BTreeSet<String> {
        let shaders = self.shaders.keys().filter_map(|n| n.strip_prefix(TEXTURES)).map(str::to_string);
        let pictures = self.game.list(TEXTURES, &PICTURES).into_iter().filter_map(|p| Some(stem(p.strip_prefix(TEXTURES)?).to_string()));
        shaders.chain(pictures).collect()
    }

    /// A picture by its path in the game; a missing or wrong extension tries TGA then JPEG, as the game does.
    fn file(&self, files: &dyn Files, path: &str, fit: Option<u32>) -> Option<Result<Picture, String>> {
        let stem = stem(path);
        PICTURES.iter().find_map(|ext| self.game.read(files, &format!("{stem}.{ext}"))).map(|data| image::decode(&data, fit).map_err(|e| format!("{path} {e}")))
    }

    /// The picture of a shader or image by its path in the game, such as `textures/base_wall/concrete`
    /// or a model's `models/powerups/armor/energy_red1.tga`: the editor picture, else the shader's own
    /// name, else its first stage, which is also how q3map2 sizes texture coordinates.
    pub fn picture(&self, files: &dyn Files, path: &str, fit: Option<u32>) -> Result<Picture, String> {
        let path = path.trim().replace('\\', "/").to_ascii_lowercase();
        let stem = stem(&path);
        let Some(shader) = self.shaders.get(stem) else {
            // Without a shader the game draws a picture opaque.
            let mut found = self.file(files, &path, fit).ok_or_else(|| format!("{path} is not in the game's files"))??;
            found.rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
            return Ok(found);
        };
        // Mirror and portal pictures are fully clear, as the game draws a view over them.
        let seen = |found: &Result<Picture, String>| !matches!(found, Ok(p) if p.rgba.iter().skip(3).step_by(4).all(|&a| a == 0));
        let candidates = [shader.editor.as_deref(), Some(path.as_str()), shader.stage.as_deref()];
        let found = candidates.into_iter().flatten().find_map(|c| self.file(files, c, fit).filter(seen)).transpose()?;
        Ok(found.unwrap_or_else(|| image::stand_in(stem.strip_prefix(TEXTURES).unwrap_or(stem))))
    }

    /// Whether the shader at `path` only adds light, which the editor cannot draw.
    pub fn additive(&self, path: &str) -> bool {
        let path = path.trim().replace('\\', "/").to_ascii_lowercase();
        self.shaders.get(stem(&path)).is_some_and(|s| s.additive)
    }

    /// A material's picture, by its name in a `.map`.
    pub fn material(&self, files: &dyn Files, name: &str, fit: Option<u32>) -> Result<Picture, String> {
        self.picture(files, &format!("{TEXTURES}{name}"), fit)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::time::Instant;

    use super::*;
    use crate::image::tests::tga_file;
    use crate::pk3::tests::zip;
    use crate::wad::tests::{Disk, Mem};

    const SCRIPT: &str = r#"
// a comment { with a brace
textures/base_wall/Glow
{
	qer_editorimage textures/base_wall/glow_ed.tga
	surfaceparm nomarks /* inline { */
	{
		map $lightmap
		rgbGen identity
	}
	{
		map "textures/base_wall/glow.tga"
		blendFunc GL_DST_COLOR GL_ZERO
	}
}
textures/sfx/flame
{
	{
		animMap 10 textures/sfx/flame1.tga textures/sfx/flame2.tga
	}
}
textures/common/caulk
{
	surfaceparm nodraw
}
textures/base_wall/glow
{
	qer_editorimage textures/other.tga
}
models/beam
{
	cull none
	{
		map models/beam.tga
		blendFunc GL_ONE GL_ONE
	}
	{
		map models/beam2.tga
		blendfunc add
	}
}
"#;

    #[test]
    fn parses_editor_pictures_and_first_stages() {
        let mut shaders = BTreeMap::new();
        parse(SCRIPT, &mut shaders);
        assert_eq!(shaders.keys().collect::<Vec<_>>(), ["models/beam", "textures/base_wall/glow", "textures/common/caulk", "textures/sfx/flame"]);
        assert!(shaders["models/beam"].additive && !shaders["textures/base_wall/glow"].additive && !shaders["textures/sfx/flame"].additive);
        let glow = &shaders["textures/base_wall/glow"];
        assert_eq!((glow.editor.as_deref(), glow.stage.as_deref()), (Some("textures/base_wall/glow_ed.tga"), Some("textures/base_wall/glow.tga")));
        assert_eq!(shaders["textures/sfx/flame"].stage.as_deref(), Some("textures/sfx/flame1.tga"));
        assert_eq!(shaders["textures/common/caulk"], Shader::default());
        for n in 0..SCRIPT.len() {
            if let Some(cut) = SCRIPT.get(..n) {
                parse(cut, &mut BTreeMap::new());
            }
        }
    }

    #[test]
    fn finds_material_pictures_as_q3map2_sizes_them() {
        let pixel = |c: u8| tga_file(2, &[vec![[c, c, c, 255]; 2]], false, false);
        let (editor, own, stage) = (pixel(10), pixel(20), pixel(30));
        let files = Mem(HashMap::from([(
            "baseq3/pak0.pk3".to_string(),
            zip(&[
                ("scripts/test.shader", SCRIPT.as_bytes(), true),
                ("textures/base_wall/glow_ed.tga", &editor, true),
                ("textures/base_wall/glow.tga", &own, false),
                ("textures/sfx/flame1.tga", &stage, false),
                ("textures/plain/brick.jpg", &pixel(40), false),
                ("textures/plain/dots.blend.tga", &pixel(50), false),
                ("textures/common/caulk.tga", &tga_file(2, &[vec![[90, 90, 90, 0]; 2]], false, false), false),
                ("textures/plain/clear.tga", &tga_file(2, &[vec![[90, 90, 90, 0]; 2]], false, false), false),
            ]),
        )]));
        let textures = Textures::open(&files);
        let names: Vec<String> = textures.names().into_iter().collect();
        assert_eq!(names, ["base_wall/glow", "base_wall/glow_ed", "common/caulk", "plain/brick", "plain/clear", "plain/dots.blend", "sfx/flame", "sfx/flame1"]);
        let first = |name: &str| textures.material(&files, name, None).map(|p| p.rgba[0]);
        assert_eq!(first("base_wall/glow"), Ok(10), "the editor picture first");
        assert_eq!(first("sfx/flame"), Ok(30), "a shader without its own picture shows its first stage");
        assert_eq!(first("plain/brick"), Ok(40), "a picture is found whatever its extension");
        assert_eq!(first("plain/dots.blend"), Ok(50), "a dot in a name is not an extension");
        assert_eq!(first("common/caulk"), Ok(200), "tools get a stand-in, also over a fully clear picture");
        assert_eq!(textures.material(&files, "plain/clear", None).map(|p| p.rgba[3]), Ok(255), "a picture without a shader is opaque");
        assert!(textures.material(&files, "nowhere/at_all", None).is_err());
    }

    const QUAKE3: &str = "/mnt/SSD/SteamLibrary/steamapps/common/Quake 3 Arena";

    #[test]
    fn lists_every_quake3_material_with_a_preview() {
        if !PathBuf::from(QUAKE3).join("baseq3/pak0.pk3").is_file() {
            eprintln!("skipped: no Quake 3 in {QUAKE3}");
            return;
        }
        let files = Disk(vec![PathBuf::from(QUAKE3)]);
        let start = Instant::now();
        let textures = Textures::open(&files);
        let names = textures.names();
        let (mut ok, mut failed, mut bytes) = (0, Vec::new(), 0usize);
        for name in &names {
            match textures.material(&files, name, Some(64)) {
                Ok(p) => {
                    assert!(p.width <= 64 && p.height <= 64 && p.rgba.len() == (p.width * p.height * 4) as usize);
                    bytes += p.rgba.len();
                    ok += 1;
                }
                Err(e) => failed.push(e),
            }
        }
        eprintln!(
            "{} pk3s, {} shaders, {} materials, {ok} pictures, {bytes} bytes in {:?}",
            textures.game.pk3s.len(),
            textures.shaders.len(),
            names.len(),
            start.elapsed()
        );
        eprintln!("failed: {failed:#?}");
        assert!(names.len() > 1500 && failed.is_empty());
        let concrete = textures.material(&files, "base_wall/concrete", None).unwrap();
        assert_eq!(concrete.full, (concrete.width, concrete.height));
        assert!(concrete.width >= 128);
    }
}
