/**
 * Un trascinamento col mouse o la penna da un `pointerdown`: parte dopo qualche pixel, segue il
 * puntatore, finisce rilasciando e si annulla con Esc. Dopo un trascinamento il clic che segue
 * (che aprirebbe il link) non passa. Col dito niente: si scorre la pagina, e c'è «Sposta».
 */
export function pointerDrag(
	e: PointerEvent,
	on: { move: (e: PointerEvent) => void; drop: (e: PointerEvent) => void; cancel: () => void }
) {
	if (e.button !== 0 || e.pointerType === 'touch') return;
	// niente selezione del testo mentre si trascina
	e.preventDefault();
	const [x0, y0] = [e.clientX, e.clientY];
	let started = false;
	const move = (ev: PointerEvent) => {
		if (!started && Math.hypot(ev.clientX - x0, ev.clientY - y0) < 5) return;
		started = true;
		ev.preventDefault();
		on.move(ev);
	};
	const finish = (then: () => void) => {
		window.removeEventListener('pointermove', move);
		window.removeEventListener('pointerup', up);
		window.removeEventListener('pointercancel', cancel);
		window.removeEventListener('keydown', key, true);
		if (!started) return;
		// il clic che segue il rilascio non apre il link
		const swallow = (ev: MouseEvent) => (ev.preventDefault(), ev.stopPropagation());
		window.addEventListener('click', swallow, { capture: true, once: true });
		setTimeout(() => window.removeEventListener('click', swallow, { capture: true }));
		then();
	};
	const up = (ev: PointerEvent) => finish(() => on.drop(ev));
	const cancel = () => finish(on.cancel);
	const key = (ev: KeyboardEvent) => {
		if (ev.key !== 'Escape' || !started) return;
		ev.preventDefault();
		cancel();
	};
	window.addEventListener('pointermove', move);
	window.addEventListener('pointerup', up);
	window.addEventListener('pointercancel', cancel);
	window.addEventListener('keydown', key, true);
}
