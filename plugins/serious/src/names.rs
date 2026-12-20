//! Readable names for Serious Sam HD's entity classes and for the numbered members of the classes ported from
//! Serious Sam 1, matched by order and type against the original game's entity properties.

/// `CSS1TriggerEntity` is `Trigger`, `SShellsItemEntity` is `ShellsItem`; SS1 ports keep the short name when two collide.
pub fn class(entity_class: &str) -> String {
    let base = entity_class.strip_suffix("Entity").unwrap_or(entity_class);
    if let Some(rest) = base.strip_prefix("CSS1") {
        return rest.into();
    }
    let short = base.strip_prefix(['C', 'S']).filter(|r| r.starts_with(|c: char| c.is_ascii_uppercase())).unwrap_or(base);
    if short == "Camera" { base.into() } else { short.into() }
}

/// The key for member `member` of property record class `record`.
pub fn key(record: &str, member: &str) -> String {
    let named = TABLE.iter().find(|(c, _)| *c == record).and_then(|(_, m)| m.iter().find(|(n, _)| *n == member)).map(|(_, k)| *k);
    match named {
        Some(k) => k.into(),
        None if member.starts_with(|c: char| c.is_ascii_digit()) => format!("m{member}"),
        None => member.strip_prefix("ep_").unwrap_or(member).into(),
    }
}

type Members = &'static [(&'static str, &'static str)];

const TRIGGER: Members = &[
    ("1", "target01"),
    ("2", "target02"),
    ("3", "target03"),
    ("4", "target04"),
    ("5", "target05"),
    ("6", "target06"),
    ("7", "target07"),
    ("8", "target08"),
    ("9", "target09"),
    ("10", "target10"),
    ("11", "event01"),
    ("12", "event02"),
    ("13", "event03"),
    ("14", "event04"),
    ("15", "event05"),
    ("16", "event06"),
    ("17", "event07"),
    ("18", "event08"),
    ("19", "event09"),
    ("20", "event10"),
    ("37", "message"),
    ("22", "message_time"),
    ("23", "message_sound"),
    ("24", "score"),
    ("25", "wait"),
    ("26", "auto_start"),
    ("27", "count"),
    ("28", "use_count"),
    ("29", "reuse_count"),
    ("30", "tell_count"),
    ("31", "active"),
    ("32", "send_range"),
    ("33", "range_event"),
];

const MOVING_BRUSH: Members = &[
    ("1", "target"),
    ("2", "auto_start"),
    ("3", "speed"),
    ("4", "wait"),
    ("5", "move_on_touch"),
    ("6", "block_action"),
    ("7", "block_damage"),
    ("8", "players_only"),
    ("10", "touch_event"),
    ("11", "touch_target"),
    ("12", "damage_sends_touch"),
    ("13", "switch"),
    ("14", "banking_speed"),
    ("15", "sound_start"),
    ("16", "sound_stop"),
    ("17", "sound_follow"),
    ("18", "health"),
    ("19", "blowup_by_bull"),
    ("20", "blowup_event"),
    ("21", "blowup_target"),
    ("22", "move_on_damage"),
    ("23", "touch_damage"),
    ("25", "debris_count"),
    ("28", "blowup_by_damager"),
];

const MOVING_BRUSH_MARKER: Members =
    &[("20", "target"), ("2", "speed"), ("3", "wait"), ("10", "tick_event"), ("11", "tick_target"), ("12", "stop_event"), ("13", "stop_target")];

const TOUCH_FIELD: Members = &[
    ("1", "enter_target"),
    ("2", "enter_event"),
    ("5", "exit_target"),
    ("6", "exit_event"),
    ("3", "active"),
    ("4", "players_only"),
    ("7", "exit_check_time"),
    ("8", "block_non_players"),
];

const DOOR_CONTROLLER: Members = &[
    ("1", "target1"),
    ("2", "target2"),
    ("3", "width"),
    ("4", "height"),
    ("5", "players_only"),
    ("6", "type"),
    ("7", "locked_message"),
    ("8", "locked_target"),
    ("9", "key"),
    ("10", "trigger_on_anything"),
    ("11", "active"),
];

const TELEPORT: Members = &[("1", "target"), ("2", "width"), ("3", "height"), ("4", "active"), ("5", "players_only"), ("6", "force_stop")];

const DAMAGER: Members = &[("1", "type"), ("2", "amount"), ("3", "to_damage"), ("4", "damage_from_triggerer")];

const SWITCH: Members = &[("1", "target"), ("2", "event"), ("3", "off_target"), ("4", "off_event"), ("5", "type"), ("6", "message"), ("7", "invisible")];

const ENEMY_MARKER: Members = &[("1", "marker_range"), ("5", "run_to_marker"), ("7", "blind"), ("8", "deaf"), ("9", "start_tactics")];

const PATH_MARKER: Members = &[("1", "next"), ("ep_colColor", "color")];

const KEY_ITEM: Members = &[("1", "key"), ("2", "size")];

const WORLD_LINK: Members = &[("1", "world")];

const PUPPET: Members = &[("30", "marker"), ("100", "death_target")];
const ITEM: Members = &[("10", "target")];
const WATCH_PLAYERS: Members = &[("1", "target")];

const TABLE: &[(&str, Members)] = &[
    ("CSS1TriggerProperties", TRIGGER),
    ("CSS1MovingBrushProperties", MOVING_BRUSH),
    ("CSS1MovingBrushMarkerProperties", MOVING_BRUSH_MARKER),
    ("CSS1TouchFieldProperties", TOUCH_FIELD),
    ("CSS1DoorControllerProperties", DOOR_CONTROLLER),
    ("CSS1TeleportProperties", TELEPORT),
    ("CSS1DamagerProperties", DAMAGER),
    ("CSS1SwitchProperties", SWITCH),
    ("CSS1EnemyMarkerProperties", ENEMY_MARKER),
    ("SPathMarkerProperties", PATH_MARKER),
    ("CSS1KeyItemProperties", KEY_ITEM),
    ("CSS1WorldLinkProperties", WORLD_LINK),
    ("SPuppetProperties", PUPPET),
    ("SBaseItemProperties", ITEM),
    ("CSS1WatchPlayersProperties", WATCH_PLAYERS),
];
