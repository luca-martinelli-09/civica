/**
 * La scelta di giorno e orario di una prenotazione, senza testi: le parti del giorno, il prezzo
 * uguale per tutti gli orari, quanto è libero un giorno e i turni di fila presi. I testi li mettono
 * i componenti (`day-choice`, `slot-picker`).
 */

export type DayPart = 'morning' | 'afternoon' | 'evening';

/** Mattina fino alle 12, pomeriggio fino alle 18, poi sera; l'ora è quella di chi guarda. */
export const dayPart = (iso: string): DayPart => {
	const h = new Date(iso).getHours();
	return h < 12 ? 'morning' : h < 18 ? 'afternoon' : 'evening';
};

/** Gli orari per parte del giorno, nell'ordine, solo le parti che ne hanno; `index` è la posizione
 * nell'elenco intero. */
export function byDayPart<T extends { starts_at: string }>(slots: T[]) {
	const parts: DayPart[] = ['morning', 'afternoon', 'evening'];
	return parts
		.map((part) => ({
			part,
			items: slots
				.map((slot, index) => ({ slot, index }))
				.filter(({ slot }) => dayPart(slot.starts_at) === part)
		}))
		.filter((g) => g.items.length > 0);
}

/** Il prezzo se è lo stesso per tutti, altrimenti `null` (allora si mostra orario per orario). */
export const commonPrice = (values: number[]): number | null =>
	values.length > 0 && values.every((v) => v === values[0]) ? values[0] : null;

export type Availability = 'open' | 'few' | 'full';

/** Quanto è libero un giorno: pieno, pochi posti (al più 3, o un quarto degli orari), libero. */
export function availability(d: {
	free: number;
	slots: number;
	places_left?: number | null;
}): Availability {
	if (d.free <= 0) return 'full';
	if (d.places_left != null && d.places_left <= 3) return 'few';
	return d.slots > 1 && d.free * 4 <= d.slots ? 'few' : 'open';
}

type Run = { starts_at: string; ends_at: string; free: boolean };

/** Con il turno `start` già scelto, toccare `i` allunga la scelta fino a lì (quanti turni) se sono
 * di fila, liberi e al più `max`; altrimenti `null`: si ricomincia da `i`. */
export function stretch(slots: Run[], start: number, i: number, max: number): number | null {
	if (start < 0 || i <= start) return null;
	const run = slots.slice(start, i + 1);
	const ok =
		run.length <= max &&
		run.every((s, j) => s.free && (j === 0 || run[j - 1].ends_at === s.starts_at));
	return ok ? run.length : null;
}
