// Opens the home page gallery's pictures and the docs' screenshots over the page; without scripts, each links to its file.
const shots = [...document.querySelectorAll(".maps a, .shot a")];
if (shots.length) {
	const icon = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;
	const viewer = document.createElement("dialog");
	viewer.className = "viewer";
	viewer.setAttribute("aria-label", "Pictures");
	viewer.innerHTML = `<div class="big"><img alt=""></div>
		<button type="button" data-step="-1" aria-label="Previous picture">${icon("m15 5-7 7 7 7")}</button>
		<button type="button" data-step="1" aria-label="Next picture">${icon("m9 5 7 7-7 7")}</button>
		<button type="button" class="close" aria-label="Close">${icon("m6 6 12 12M18 6 6 18")}</button>
		<p aria-live="polite"></p>`;
	document.body.append(viewer);
	if (shots.length === 1) viewer.querySelectorAll("[data-step], p").forEach((el) => (el.hidden = true));

	let at = 0;
	const show = (i) => {
		at = (i + shots.length) % shots.length;
		const big = viewer.querySelector("img");
		big.src = shots[at].href;
		big.alt = shots[at].querySelector("img").alt;
		const pins = [...shots[at].parentElement.querySelectorAll(".pin")].map((p) => p.cloneNode(true));
		for (const p of pins) p.inert = true;
		big.parentElement.replaceChildren(big, ...pins);
		viewer.querySelector("p").textContent = `${at + 1} of ${shots.length}`;
	};
	shots.forEach((a, i) => a.addEventListener("click", (e) => {
		if (e.ctrlKey || e.metaKey || e.shiftKey) return;
		e.preventDefault();
		show(i);
		viewer.showModal();
	}));
	viewer.addEventListener("click", (e) => {
		const button = e.target.closest("button");
		if (button?.dataset.step) show(at + Number(button.dataset.step));
		else if (button || e.target === viewer) viewer.close();
	});
	viewer.addEventListener("keydown", (e) => {
		const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
		if (step) show(at + step);
	});
	// A sideways swipe turns the page, unless the picture is zoomed in.
	let from = null;
	viewer.addEventListener("touchstart", (e) => (from = e.touches.length === 1 && visualViewport.scale < 1.05 ? e.touches[0] : null), { passive: true });
	viewer.addEventListener("touchend", (e) => {
		const x = from ? e.changedTouches[0].clientX - from.clientX : 0;
		if (Math.abs(x) > 40 && Math.abs(x) > Math.abs(e.changedTouches[0].clientY - from.clientY)) show(at - Math.sign(x));
		from = null;
	});
}
