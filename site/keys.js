// The shortcuts page: a keyboard, a search box and other editors' keys, all working on the page's own lists.
const MODS = ["ctrl", "shift", "alt"];
const NAMES = { comma: ",", period: ".", slash: "/", minus: "-", plus: "=", control: "ctrl", esc: "escape", del: "delete", pgup: "pageup", pgdn: "pagedown", enter: "enter", return: "enter" };
const ARROWS = ["up", "down", "left", "right"];
// Groups with a color on the keyboard; the rest share one.
const KINDS = { Tools: "tools", "Look around": "view", "Change the look": "view", "Hide and lock": "hide", "Grid and snapping": "grid" };
// Name, or name:width in keys; _ is a gap.
const BOARD = `Escape _:.5 F1 F2 F3 F4 _:.5 F5 F6 F7 F8 _:.5 F9 F10 F11 F12 _:.5 Delete
\` 1 2 3 4 5 6 7 8 9 0 - = Back:2 Home
Tab:1.5 Q W E R T Y U I O P [ ] \\:1.5 PageUp
Caps:1.75 A S D F G H J K L ; ' Enter:2.25 PageDown
Shift:2.25 Z X C V B N M , . / Shift:1.75 Up End
Ctrl:1.25 _:1.25 Alt:1.25 Space:6.25 Alt:1.5 Ctrl:1.5 Left Down Right`;
const CAPS = { Escape: "Esc", Delete: "Del", PageUp: "PgUp", PageDown: "PgDn", Up: "↑", Down: "↓", Left: "←", Right: "→" };

// What a key says when the command's own name does not fit on it.
const SHORT = {
	"Cancel the current drag or tool step": "Cancel",
	"Keyboard Shortcuts": "All keys",
	"Rename Layer or Group": "Rename",
	"Search Commands": "Search",
	"Run Last Profile": "Play",
	"Cancel Run": "Stop",
	"Focus Selection": "Focus",
	"Next Render Mode": "Next look",
	"Previous Leak Point": "Prev leak",
	"Next Leak Point": "Next leak",
	"Drop to Floor": "Drop",
	"Nudge the selection one grid step": "Nudge",
	"Nudge the selection one unit": "Nudge 1",
	"Nudge a copy of the selection": "Nudge copy",
	"Nudge the selection along the ground or up and down": "Nudge",
	"Snap to Grid": "Grid snap",
	"Snap to Corners": "Corner snap",
	"Snap to Surfaces": "Surface snap",
	"Apply Current Material": "Paint",
	"Move to Pointer": "Bring here",
	"Texture Lock": "Texture lock",
	"Link 2D Zoom": "Link zoom",
	"Materials Panel": "Mate\u00adrials",
	"Rotate 90° Clockwise": "Turn right",
	"Rotate 90° Counter-Clockwise": "Turn left",
	"Duplicate": "Dupli\u00adcate",
	"Find Entities": "Find",
	"Merge Brushes": "Merge",
	"Snap Selection to Grid": "To grid",
	"Transform": "Trans\u00adform",
	"Preferences": "Set\u00adtings",
	"Select Groups": "Groups",
	"Select Objects": "Objects",
	"Select Solids": "Solids",
	"Check for Problems": "Check",
	"Duplicate Linked": "Linked copy",
	"Duplicate and Grab": "Grab copy",
	"Next Block Shape": "Next shape",
	"Move to World": "To world",
	"Make Prefab Local": "Local prefab",
	"Save Selection as Prefab": "Save prefab",
	"Search Scene": "Search scene",
	"Paste where it was copied": "In place",
	"Make Mirror Group": "Mirror",
	"SDK Settings": "SDK",
	"Subtract": "Sub\u00adtract",
	"Ungroup": "Un\u00adgroup",
	"Textured": "Tex\u00adtured",
	"Flat Shaded": "Flat",
	"Wireframe": "Wire\u00adframe",
	"Color by Slope": "Slope colors",
	"Color Brushes by Object": "Object colors",
	"Reload Prefabs": "Reload prefabs",
	"Undo in Selection": "Undo here",
	"Redo in Selection": "Redo here",
	"Sweep Along Path": "Sweep",
	"Array Along Path": "Array path",
	"Rotate with Pointer": "Rotate",
	"Scale with Pointer": "Scale",
};

const token = (t) => NAMES[t.toLowerCase()] || t.toLowerCase();
const chords = (cell) => {
	if (cell.querySelector("em")) return [];
	const list = cell.textContent.trim().split(", ").map((c) => c.split("+").map(token));
	return list.flatMap((c) => (c.includes("arrow keys") ? ARROWS.map((a) => c.with(c.indexOf("arrow keys"), a)) : [c]));
};
const columns = [...document.querySelectorAll(".key-groups")];
const rows = columns.flatMap((el) => [...el.querySelectorAll("tbody tr")]).map((tr) => {
	const [name, cell] = tr.cells;
	const section = tr.closest("section");
	return { tr, section, cell, own: cell.innerHTML, label: name.textContent, group: section.querySelector("h3").firstChild.textContent, chords: chords(cell), anywhere: columns[0].contains(tr) };
});
const presets = document.getElementById("presets").closest("section").querySelector("table");
const editors = [...presets.tHead.rows[0].cells].slice(1).map((c) => c.textContent);
const unbound = [...document.getElementById("commands-without-a-key").closest("section").querySelectorAll("li")].map((li) => li.textContent);

const finder = document.querySelector(".finder");
finder.innerHTML = `<div class="finder-bar">
	<label>What do you want to do?<input type="search" placeholder="Try hollow, or Ctrl+D" autocomplete="off" spellcheck="false"></label>
	<label>Whose keys do you use?<select><option>MapCraft</option>${editors.map((e) => `<option>${e}</option>`).join("")}</select></label>
</div>
<div class="keyboard" aria-hidden="true">${BOARD.split("\n").map((line) => line.split(" ").map((k) => {
	const [, name, width = 1] = k.match(/^(.+?)(?::([\d.]+))?$/);
	const size = `style="grid-column: span ${width * 4}"`;
	return name === "_" ? `<i ${size}></i>` : `<button type="button" tabindex="-1" data-key="${token(name)}" ${size}><b>${CAPS[name] || name}</b><span></span></button>`;
}).join("")).join("")}</div>
<div class="keyboard-help">
	<p>Click a key to see what it does. Click <kbd>Shift</kbd>, <kbd>Ctrl</kbd> or <kbd>Alt</kbd> to see the keys you hold it with.</p>
	<p class="legend"><span><i class="tools"></i>Tools</span><span><i class="view"></i>Views</span><span><i class="hide"></i>Hide and show</span><span><i class="grid"></i>Grid</span></p>
</div>
<p class="finder-status" role="status"></p>`;
const box = finder.querySelector("input");
const status = finder.querySelector(".finder-status");
const keys = [...finder.querySelectorAll("button")];
const known = new Set([...keys.map((k) => k.dataset.key), ...rows.flatMap((r) => r.chords.flat())]);

const read = () => {
	const words = box.value.trim().split(/[\s+]+/).filter(Boolean).map(token);
	const mods = MODS.filter((m) => words.includes(m));
	const rest = words.filter((w) => !MODS.includes(w));
	return { words, mods, key: rest[0], isChord: words.length > 0 && rest.length < 2 && rest.every((w) => known.has(w)) };
};
const same = (chord, mods) => MODS.every((m) => chord.includes(m) === mods.includes(m));

// What a key does everywhere in MapCraft while these modifiers are held.
const does = (id, mods) => rows.find((r) => r.anywhere && r.chords.some((c) => c.length === mods.length + 1 && c.includes(id) && same(c, mods)));

const show = () => {
	const { words, mods, key, isChord } = read();
	const pressed = (c) => (key ? c.includes(key) && (!mods.length || same(c, mods)) : same(c, mods));
	// A key's name can also start a word: "home", "delete". Anything else can be anywhere in the row.
	const named = (r) => words.every((w) => ` ${r.label} ${r.group} ${r.cell.textContent}`.toLowerCase().includes(isChord ? ` ${w}` : w));
	const found = (r) => r.chords.length > 0 && ((isChord && r.chords.some(pressed)) || ((!isChord || (!mods.length && key.length > 1)) && named(r)));
	let count = 0;
	for (const r of rows) {
		r.tr.hidden = !found(r);
		count += !r.tr.hidden;
	}
	for (const s of new Set(rows.map((r) => r.section))) s.hidden = !s.querySelector("tbody tr:not([hidden])");
	const inTools = columns[1].querySelector(".block:not([hidden])");
	columns[1].hidden = columns[1].previousElementSibling.hidden = !inTools;

	// A search that finds one shortcut, or names one in full, shows it on the keyboard.
	const left = isChord ? [] : rows.filter((r) => !r.tr.hidden);
	const only = (left.length === 1 ? left[0] : left.find((r) => r.label.toLowerCase() === words.join(" ")))?.chords[0] || [];
	const layer = isChord ? mods : MODS.filter((m) => only.includes(m));
	for (const k of keys) {
		const id = k.dataset.key;
		const isMod = MODS.includes(id);
		const row = !isMod && does(id, layer);
		k.className = isMod ? "mod" : row ? KINDS[row.group] || "used" : "";
		k.title = row ? row.label : "";
		k.classList.toggle("on", isChord ? words.includes(id) : only.includes(id));
		k.disabled = !isMod && !rows.some((r) => r.chords.some((c) => c.includes(id)));
		k.lastChild.textContent = row ? SHORT[row.label] || row.label.replace(/ (Tool|Panel|Selected|90° (Counter-)?Clockwise)$/, "") : "";
		if (isMod) k.lastChild.textContent = `+${new Set(keys.map((o) => o.dataset.key).filter((o) => !MODS.includes(o) && does(o, [id]))).size} keys`;
	}

	const spare = isChord ? [] : unbound.filter((u) => words.every((w) => u.toLowerCase().includes(w)));
	const text = [];
	if (words.length && count) text.push(`${count} ${count === 1 ? "shortcut" : "shortcuts"}.`);
	if (words.length && !count && isChord) text.push(`Nothing uses ${box.value.trim()} yet.`);
	if (words.length && !count && !isChord && !spare.length) text.push(`Nothing is called \u201c${box.value.trim()}\u201d. Try another word.`);
	if (words.length && spare.length) text.push(`Without a key: ${spare.slice(0, 5).join(", ")}${spare.length > 5 ? ` and ${spare.length - 5} more` : ""}.`);
	status.textContent = text.join(" ");
};

finder.querySelector(".keyboard").addEventListener("click", (e) => {
	const k = e.target.closest("button");
	if (!k) return;
	const now = read();
	const id = k.dataset.key;
	const held = now.isChord ? now.mods : [];
	const mods = MODS.includes(id) ? MODS.filter((m) => held.includes(m) !== (m === id)) : held;
	const old = now.isChord ? now.key : undefined;
	const key = MODS.includes(id) ? old : old === id ? undefined : id;
	box.value = [...mods, key].filter(Boolean).map((t) => t[0].toUpperCase() + t.slice(1)).join("+");
	show();
});
box.addEventListener("input", show);
finder.querySelector("select").addEventListener("change", (e) => {
	const column = editors.indexOf(e.target.value) + 1;
	const theirs = new Map([...presets.tBodies[0].rows].map((tr) => [tr.cells[0].textContent, tr.cells[column].innerHTML]));
	for (const r of rows) {
		r.cell.innerHTML = (column && theirs.get(r.label)) || r.own;
		r.chords = chords(r.cell);
	}
	show();
});
show();
