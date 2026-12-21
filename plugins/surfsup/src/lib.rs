//! SurfsUp tools for MapCraft: SURGE surf ramps and bhop platform layouts as generator groups,
//! and imports of maps made with the SurfsUp SDK.

mod bhop;
mod import;
mod momentum;
mod ramp;
mod scn;
mod trimesh;
mod tscn;
mod validate;
mod zon;

use glam::DVec3;
use mapcraft::plugin::host;
use mapcraft::plugin::types::{Brush, CommandSpec, Entity, Face, Hull, ImporterSpec, IntegerRange, NumberRange, ParamKind, ParamSpec, TexAxis, Value, Vec3};

wit_bindgen::generate!({ path: "../../wit", world: "scalable-plugin" });

const SHAPES: &[&str] = &["Straight", "Left", "Right", "Up", "Down", "Dip", "Arc", "Spiral", "S-Curve"];
const SKIP: &str = "tools/skip";

struct SurfsUp;

fn spec(id: &str, label: &str, help: &str, kind: ParamKind, initial: Value) -> ParamSpec {
    ParamSpec { id: id.into(), label: label.into(), help: help.into(), kind, initial }
}

fn number(id: &str, label: &str, help: &str, min: f64, max: f64, initial: f64) -> ParamSpec {
    spec(id, label, help, ParamKind::Number(NumberRange { min, max, step: 1.0 }), Value::Number(initial))
}

fn integer(id: &str, label: &str, help: &str, min: i64, max: i64, initial: i64) -> ParamSpec {
    spec(id, label, help, ParamKind::Integer(IntegerRange { min, max }), Value::Integer(initial))
}

fn choice(id: &str, label: &str, help: &str, options: &[&str], initial: &str) -> ParamSpec {
    spec(id, label, help, ParamKind::Choice(options.iter().map(|s| s.to_string()).collect()), Value::Text(initial.into()))
}

fn toggle(id: &str, label: &str, help: &str, initial: bool) -> ParamSpec {
    spec(id, label, help, ParamKind::Toggle, Value::Toggle(initial))
}

fn material(id: &str, label: &str, help: &str) -> ParamSpec {
    spec(id, label, help, ParamKind::Material, Value::Text(String::new()))
}

/// Typed access to the parameters the host sends; it already filled and clamped them.
struct Params(Vec<Param>);

impl Params {
    fn get(&self, id: &str) -> Option<&Value> {
        self.0.iter().find(|p| p.id == id).map(|p| &p.value)
    }

    fn num(&self, id: &str, default: f64) -> f64 {
        match self.get(id) {
            Some(Value::Number(n)) => *n,
            Some(Value::Integer(i)) => *i as f64,
            _ => default,
        }
    }

    fn int(&self, id: &str, default: i64) -> i64 {
        match self.get(id) {
            Some(Value::Integer(i)) => *i,
            Some(Value::Number(n)) => n.round() as i64,
            _ => default,
        }
    }

    fn flag(&self, id: &str) -> bool {
        matches!(self.get(id), Some(Value::Toggle(true)))
    }

    fn text(&self, id: &str) -> &str {
        match self.get(id) {
            Some(Value::Text(s)) => s,
            _ => "",
        }
    }
}

fn v(p: DVec3) -> Vec3 {
    Vec3 { x: p.x, y: p.y, z: p.z }
}

fn ramp_command() -> CommandSpec {
    let d = ramp::Ramp::default();
    CommandSpec {
        id: "surf_ramp".into(),
        label: "Surf Ramp".into(),
        menu: "SurfsUp/Surf Ramp".into(),
        generator: true,
        params: vec![
            choice("shape", "Path/Shape", "The path the ramp follows", SHAPES, "Straight"),
            choice("turn", "Path/Turn", "Which way spirals and S-curves turn first", &["Right", "Left"], "Right"),
            number("size", "Path/Length or radius", "Straight length, or the turn radius at the ramp's center line", 0.0, 65536.0, d.size),
            number("angle", "Path/Angle", "Degrees of turn or pitch for curved shapes", 0.0, 1440.0, d.angle),
            number("rise", "Path/Rise", "Height a spiral climbs over its whole angle", -65536.0, 65536.0, d.rise),
            number("bank", "Path/Bank", "Degrees the ramp leans into turns", -89.0, 89.0, d.bank),
            integer("smoothness", "Path/Segments", "Brushes along a curved ramp", 3, 256, d.smoothness as i64),
            choice("style", "Profile/Style", "A solid wedge, or a thin slab under the surf face", &["Wedge", "Thin"], "Wedge"),
            choice("surf", "Profile/Surf side", "Which side faces the player; Inside makes a trough", &["Left", "Right", "Both", "Inside"], "Left"),
            number("width", "Profile/Width", "Width of the cross-section", 1.0, 8192.0, d.width),
            number("height", "Profile/Height", "Height of the peak", 1.0, 8192.0, d.height),
            number("tip", "Profile/Tip", "Height of a slab under a wedge, below the surf face", 0.0, 8192.0, d.tip),
            number("thickness", "Profile/Thickness", "Slab thickness of a thin ramp", 1.0, 1024.0, d.thickness),
            number("drop", "Path/Drop", "Height the ramp loses over its length", -65536.0, 65536.0, d.drop),
            number("ridge", "Profile/Ridge", "Width of a flat top on the peak, or of an Inside ramp's floor", 0.0, 2048.0, d.ridge),
            number("gap", "Path/Gap", "Space between pieces, for a broken ramp to strafe across", 0.0, 4096.0, d.gap),
            number(
                "end_slope",
                "Path/End slope",
                "Straight only: how far the base reaches past the top at each end; negative undercuts, and length 0 makes a pyramid",
                -8192.0,
                8192.0,
                d.end_slope,
            ),
            number("lead_in", "Path/Lead in", "A straight run before a curve", 0.0, 65536.0, d.lead_in),
            number("lead_out", "Path/Lead out", "A straight run after a curve", 0.0, 65536.0, d.lead_out),
            material("surf_material", "Materials/Surf material", "Empty uses the material picked in the browser"),
            material("side_material", "Materials/Side material", "Empty uses the material picked in the browser"),
            material("bottom_material", "Materials/Bottom material", "Empty uses the side material"),
            spec(
                "uv_scale",
                "Materials/UV scale",
                "Map units per texel; the texture runs along the ramp",
                ParamKind::Number(NumberRange { min: 0.01, max: 64.0, step: 0.05 }),
                Value::Number(1.0),
            ),
            number("trim_top", "Trim/Trim top", "Trim this far down each surf face from its top; 0 for none", 0.0, 8192.0, d.trim_top),
            number("trim_bottom", "Trim/Trim bottom", "Trim this far up each surf face from its bottom edge; 0 for none", 0.0, 8192.0, d.trim_bottom),
            spec(
                "trim_depth",
                "Trim/Trim depth",
                "How far the trim stands off the surf face",
                ParamKind::Number(NumberRange { min: 0.25, max: 256.0, step: 0.25 }),
                Value::Number(d.trim_depth),
            ),
            material("trim_material", "Trim/Trim material", "Empty uses the side material"),
            toggle(
                "skip_hidden",
                "Materials/Skip hidden faces",
                "Puts tools/skip on faces pressed between pieces, so see-through materials do not show them; the game does not draw them",
                true,
            ),
        ],
    }
}

fn bhop_command() -> CommandSpec {
    let d = bhop::Bhop::default();
    CommandSpec {
        id: "bhop".into(),
        label: "Bhop Platforms".into(),
        menu: "SurfsUp/Bhop Platforms".into(),
        generator: true,
        params: vec![
            choice("pattern", "Pattern", "How the platforms are laid out", &["Linear", "Grid", "Spiral"], "Linear"),
            integer("count", "Platforms", "How many platforms", 1, 4096, d.count as i64),
            number("width", "Platform/Width", "Platform size along X", 1.0, 8192.0, d.size.x),
            number("depth", "Platform/Depth", "Platform size along Y", 1.0, 8192.0, d.size.y),
            number("height", "Platform/Height", "Platform thickness", 1.0, 8192.0, d.size.z),
            number("variation", "Platform/Size variation", "Each platform's size changes by up to this fraction", 0.0, 0.9, d.variation),
            integer("seed", "Platform/Seed", "Changes the size variation", 1, i64::from(u32::MAX), d.seed as i64),
            number("spacing", "Linear/Spacing", "Distance between platforms", 0.0, 65536.0, d.spacing),
            number("rise", "Linear/Rise", "Height gained per platform", -8192.0, 8192.0, d.rise),
            number("heading", "Linear/Heading", "Direction in degrees from +X", -360.0, 360.0, d.heading),
            number("zigzag", "Linear/Zigzag", "Sideways swing, 0 for a straight line", 0.0, 8192.0, d.zigzag),
            integer("columns", "Grid/Columns", "Platforms per row", 1, 256, d.columns as i64),
            integer("rows", "Grid/Rows", "Number of rows", 1, 256, d.rows as i64),
            number("grid_spacing", "Grid/Grid spacing", "Distance between platforms", 0.0, 65536.0, d.grid_spacing),
            number("row_rise", "Grid/Row rise", "Height gained per row", -8192.0, 8192.0, d.row_rise),
            toggle("stagger", "Grid/Stagger", "Shift every other row by half a step", d.stagger),
            number("radius", "Spiral/Radius", "Starting radius", 0.0, 65536.0, d.radius),
            number("radius_per_turn", "Spiral/Radius per turn", "Growth per full turn", -65536.0, 65536.0, d.radius_per_turn),
            number("angle_step", "Spiral/Angle step", "Degrees between platforms", 1.0, 360.0, d.angle_step),
            number("rise_per_turn", "Spiral/Rise per turn", "Height gained per full turn", -65536.0, 65536.0, d.rise_per_turn),
            toggle("clockwise", "Spiral/Clockwise", "Turn clockwise seen from above", d.clockwise),
            choice("shape", "Platform/Shape", "The platform's outline", &["Box", "Triangle", "Cylinder"], "Box"),
            toggle("face_path", "Face the path", "Turn each platform to point at the next", false),
            number("jitter", "Jitter", "Each platform moves sideways by up to this much", 0.0, 8192.0, d.jitter),
            material("material", "Platform/Material", "Empty uses the material picked in the browser"),
            toggle("zones", "Platform/Bhop zones", "Puts a bhop_zone over each platform, so landing on it does not reset the run", false),
        ],
    }
}

/// The value paired with the chosen option; `options` and `values` have the same length.
fn pick<T: Copy>(options: &[&str], values: &[T], chosen: &str) -> T {
    values[options.iter().position(|o| *o == chosen).unwrap_or(0)]
}

fn ramp_settings(p: &Params) -> ramp::Ramp {
    use ramp::{Shape, Style, Surf, Turn};
    ramp::Ramp {
        shape: pick(
            SHAPES,
            &[Shape::Straight, Shape::Left, Shape::Right, Shape::Up, Shape::Down, Shape::Dip, Shape::Arc, Shape::Spiral, Shape::SCurve],
            p.text("shape"),
        ),
        turn: pick(&["Right", "Left"], &[Turn::Right, Turn::Left], p.text("turn")),
        size: p.num("size", 1024.0),
        angle: p.num("angle", 90.0),
        rise: p.num("rise", 512.0),
        bank: p.num("bank", 0.0),
        smoothness: p.int("smoothness", 16).clamp(3, 256) as usize,
        style: pick(&["Wedge", "Thin"], &[Style::Wedge, Style::Thin], p.text("style")),
        surf: pick(&["Left", "Right", "Both", "Inside"], &[Surf::Left, Surf::Right, Surf::Both, Surf::Inside], p.text("surf")),
        width: p.num("width", 416.0),
        height: p.num("height", 512.0),
        tip: p.num("tip", 64.0),
        thickness: p.num("thickness", 64.0),
        drop: p.num("drop", 0.0),
        ridge: p.num("ridge", 0.0),
        gap: p.num("gap", 0.0),
        end_slope: p.num("end_slope", 0.0),
        lead_in: p.num("lead_in", 0.0),
        lead_out: p.num("lead_out", 0.0),
        trim_top: p.num("trim_top", 0.0),
        trim_bottom: p.num("trim_bottom", 0.0),
        trim_depth: p.num("trim_depth", 1.0),
    }
}

fn surf_ramp(p: &Params) -> Result<Output, String> {
    use ramp::Shape;
    let r = ramp_settings(p);
    // Every surf face spans the full width horizontally, whichever side it is on.
    let face = ramp::slope_angle(r.width, r.height);
    if face < ramp::SURF_MIN_ANGLE {
        host::log(&format!("The surf face is {face:.1} degrees; under {} degrees is walkable floor, not surfable.", ramp::SURF_MIN_ANGLE));
    }
    if r.shape != Shape::Straight {
        let step = r.angle / r.smoothness as f64;
        if step > ramp::MAX_SEGMENT_DEGREES {
            let needed = (r.angle / ramp::MAX_SEGMENT_DEGREES).ceil();
            host::log(&format!("Each segment turns {step:.1} degrees; above 5 the seams can catch players, so use at least {needed} segments."));
        }
    }
    let (surf, side) = (p.text("surf_material"), p.text("side_material"));
    let or_side = |id: &str| if p.text(id).is_empty() { side } else { p.text(id) };
    let (bottom, trim) = (or_side("bottom_material"), or_side("trim_material"));
    let scale = p.num("uv_scale", 1.0);
    let skip_hidden = p.flag("skip_hidden");
    let axis = |(a, offset): ramp::UvAxis| TexAxis { axis: v(a.normalize_or_zero()), offset: offset / scale, scale: scale / a.length().max(1e-9) };
    let brush = |piece: ramp::Piece, [surf, side, bottom]: [&str; 3]| {
        let faces = piece
            .faces
            .into_iter()
            .map(|f| Face {
                points: (v(f.points[0]), v(f.points[1]), v(f.points[2])),
                material: match f.slot {
                    _ if skip_hidden && f.inner => SKIP,
                    ramp::Slot::Surf => surf,
                    ramp::Slot::Side => side,
                    ramp::Slot::Bottom => bottom,
                }
                .to_string(),
                uv: f.uv.map(|(u, w)| (axis(u), axis(w))),
                attrs: Vec::new(),
                disp: None,
            })
            .collect();
        Brush::Faces(faces)
    };
    let brushes = ramp::build(&r)?.into_iter().map(|piece| brush(piece, [surf, side, bottom])).collect();
    let strips: Vec<Brush> = ramp::trim(&r)?.into_iter().map(|piece| brush(piece, [trim; 3])).collect();
    // Trim is drawn but never collides, so it cannot catch players.
    let entities = if strips.is_empty() {
        Vec::new()
    } else {
        vec![Entity { classname: "func_illusionary".into(), properties: Vec::new(), connections: Vec::new(), brushes: strips }]
    };
    Ok(Output { brushes, entities, groups: Vec::new(), materials: Vec::new(), lighting: Vec::new() })
}

fn bhop(p: &Params) -> Output {
    use bhop::Pattern;
    let b = bhop::Bhop {
        pattern: pick(&["Linear", "Grid", "Spiral"], &[Pattern::Linear, Pattern::Grid, Pattern::Spiral], p.text("pattern")),
        count: p.int("count", 30).clamp(1, 4096) as usize,
        size: DVec3::new(p.num("width", 192.0), p.num("depth", 192.0), p.num("height", 16.0)),
        variation: p.num("variation", 0.0),
        seed: p.int("seed", 1).max(1) as u64,
        spacing: p.num("spacing", 320.0),
        rise: p.num("rise", 64.0),
        heading: p.num("heading", 0.0),
        zigzag: p.num("zigzag", 0.0),
        columns: p.int("columns", 5).clamp(1, 256) as usize,
        rows: p.int("rows", 6).clamp(1, 256) as usize,
        grid_spacing: p.num("grid_spacing", 384.0),
        row_rise: p.num("row_rise", 128.0),
        stagger: p.flag("stagger"),
        radius: p.num("radius", 192.0),
        radius_per_turn: p.num("radius_per_turn", 64.0),
        angle_step: p.num("angle_step", 45.0),
        rise_per_turn: p.num("rise_per_turn", 384.0),
        clockwise: p.flag("clockwise"),
        jitter: p.num("jitter", 0.0),
    };
    let material = p.text("material").to_string();
    let sides = match p.text("shape") {
        "Triangle" => 3,
        "Cylinder" => 12,
        _ => 4,
    };
    let platforms = bhop::platforms(&b);
    let (brushes, zones): (Vec<Brush>, Vec<Option<Entity>>) = platforms
        .iter()
        .enumerate()
        .map(|(i, (c, s))| {
            let toward = platforms.get(i + 1).map(|n| n.0 - *c).or_else(|| i.checked_sub(1).and_then(|j| platforms.get(j)).map(|n| *c - n.0));
            let yaw = match toward {
                Some(d) if p.flag("face_path") && d.truncate().length() > 1e-9 => d.y.atan2(d.x),
                _ => 0.0,
            };
            let h = *s / 2.0;
            let outline: Vec<(f64, f64)> = if sides == 4 {
                vec![(-h.x, -h.y), (h.x, -h.y), (h.x, h.y), (-h.x, h.y)]
            } else {
                (0..sides).map(|k| (k as f64 / sides as f64) * std::f64::consts::TAU).map(|a| (a.cos() * h.x, a.sin() * h.y)).collect()
            };
            let (sin, cos) = yaw.sin_cos();
            let hull = |low: f64, high: f64, material: &str| {
                let points = outline.iter().flat_map(|(x, y)| [low, high].map(|z| v(*c + DVec3::new(x * cos - y * sin, x * sin + y * cos, z)))).collect();
                Brush::Hull(Hull { points, material: material.into(), surfaces: Vec::new() })
            };
            let zone = p.flag("zones").then(|| Entity {
                classname: "bhop_zone".into(),
                properties: Vec::new(),
                connections: Vec::new(),
                brushes: vec![hull(h.z, h.z + bhop::ZONE_HEIGHT, import::TRIGGER)],
            });
            (hull(-h.z, h.z, &material), zone)
        })
        .unzip();
    Output { brushes, entities: zones.into_iter().flatten().collect(), groups: Vec::new(), materials: Vec::new(), lighting: Vec::new() }
}

impl Guest for SurfsUp {
    fn manifest() -> Manifest {
        Manifest {
            id: "surfsup".into(),
            name: "SurfsUp".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            commands: vec![ramp_command(), bhop_command()],
            materials: false,
            importers: vec![
                ImporterSpec {
                    id: "pck".into(),
                    label: "SurfsUp SDK map".into(),
                    extensions: vec!["pck".into(), "tscn".into(), "scn".into()],
                    sdk: Some("surfsup".into()),
                },
                ImporterSpec { id: "zon".into(), label: "SurfTimer zones".into(), extensions: vec!["zon".into()], sdk: Some("surfsup".into()) },
                ImporterSpec { id: "momentum".into(), label: "Momentum Mod zones".into(), extensions: vec!["json".into()], sdk: Some("surfsup".into()) },
            ],
            exporters: Vec::new(),
            validates: true,
            models: Vec::new(),
        }
    }

    fn run_command(id: String, params: Vec<Param>, _context: Context) -> Result<Output, String> {
        let p = Params(params);
        match id.as_str() {
            "surf_ramp" => surf_ramp(&p),
            "bhop" => Ok(bhop(&p)),
            other => Err(format!("unknown command {other}")),
        }
    }

    fn import_file(importer: String, name: String, data: Vec<u8>, _context: Context) -> Result<Output, String> {
        if importer == "zon" {
            let entities = zon::import(&String::from_utf8_lossy(&data))?;
            return Ok(Output { brushes: Vec::new(), entities, groups: Vec::new(), materials: Vec::new(), lighting: Vec::new() });
        }
        if importer == "momentum" {
            let (entities, notes) = momentum::import(&String::from_utf8_lossy(&data))?;
            notes.iter().for_each(|line| host::log(line));
            return Ok(Output { brushes: Vec::new(), entities, groups: Vec::new(), materials: Vec::new(), lighting: Vec::new() });
        }
        let imported = import::import(&name, &data)?;
        imported.log.iter().for_each(|line| host::log(line));
        Ok(imported.output)
    }

    fn list_materials() -> Result<Vec<MaterialInfo>, String> {
        Ok(Vec::new())
    }

    fn export_file(_exporter: String, _map: MapData, _context: Context) -> Result<Vec<u8>, String> {
        Err("this plugin exports no files".into())
    }
    fn load_materials(names: Vec<String>) -> Vec<Option<Image>> {
        names.iter().map(|_| None).collect()
    }

    fn load_model(path: String) -> Result<Model, String> {
        Err(format!("this plugin reads no models: {path}"))
    }

    fn validate(map: MapData) -> Vec<Issue> {
        validate::check(&map)
    }

    fn list_models() -> Vec<String> {
        Vec::new()
    }

    fn compile_issues(_map: MapData, _log: Vec<String>) -> Vec<Issue> {
        Vec::new()
    }
}

impl exports::mapcraft::plugin::resize::Guest for SurfsUp {
    fn scale_params(command: String, params: Vec<Param>, scale: Vec3) -> Option<Vec<Param>> {
        let s = DVec3::new(scale.x, scale.y, scale.z);
        if command != "surf_ramp" || !s.is_finite() || s.min_element() <= 0.0 {
            return None;
        }
        let r = ramp::scaled(&ramp_settings(&Params(params)), s);
        let lengths = [
            ("size", r.size),
            ("rise", r.rise),
            ("width", r.width),
            ("height", r.height),
            ("tip", r.tip),
            ("thickness", r.thickness),
            ("drop", r.drop),
            ("ridge", r.ridge),
            ("gap", r.gap),
            ("end_slope", r.end_slope),
            ("lead_in", r.lead_in),
            ("lead_out", r.lead_out),
            ("trim_top", r.trim_top),
            ("trim_bottom", r.trim_bottom),
            ("trim_depth", r.trim_depth),
        ];
        Some(lengths.into_iter().map(|(id, n)| Param { id: id.into(), value: Value::Number(n) }).collect())
    }
}

export!(SurfsUp);

#[cfg(test)]
mod tests {
    use super::*;

    fn run(values: &[(&str, Value)]) -> Output {
        bhop(&Params(values.iter().map(|(id, value)| Param { id: (*id).into(), value: value.clone() }).collect()))
    }

    #[test]
    fn bhop_zones_stand_on_every_platform() {
        assert!(run(&[]).entities.is_empty(), "zones are off unless asked for");
        const { assert!(bhop::ZONE_HEIGHT >= 2.0 * 39.37, "SurfsUp raises a thinner jump area itself") };
        for pattern in ["Linear", "Grid", "Spiral"] {
            for shape in ["Box", "Triangle", "Cylinder"] {
                let out = run(&[
                    ("pattern", Value::Text(pattern.into())),
                    ("shape", Value::Text(shape.into())),
                    ("count", Value::Integer(9)),
                    ("variation", Value::Number(0.3)),
                    ("jitter", Value::Number(40.0)),
                    ("face_path", Value::Toggle(true)),
                    ("zones", Value::Toggle(true)),
                ]);
                assert_eq!((out.brushes.len(), out.entities.len()), (9, 9), "{pattern} {shape}");
                for (platform, entity) in out.brushes.iter().zip(&out.entities) {
                    let (Brush::Hull(platform), [Brush::Hull(zone)]) = (platform, entity.brushes.as_slice()) else { panic!("{pattern} {shape}: not hulls") };
                    assert_eq!((entity.classname.as_str(), zone.material.as_str()), ("bhop_zone", "tools/trigger"));
                    assert_eq!(zone.points.len(), platform.points.len());
                    for (top, column) in platform.points.iter().skip(1).step_by(2).zip(zone.points.chunks(2)) {
                        let [low, high] = column else { panic!("{pattern} {shape}: an odd corner") };
                        assert_eq!((low.x, low.y, low.z), (top.x, top.y, top.z), "{pattern} {shape}: the zone stands on the platform's top");
                        assert_eq!((high.x, high.y), (top.x, top.y));
                        assert!((high.z - top.z - bhop::ZONE_HEIGHT).abs() < 1e-9);
                    }
                }
            }
        }
    }
}
