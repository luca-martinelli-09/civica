/** Viste dei calendari (registro, presenze, prenotazioni) e i loro periodi, in ora locale. */
export type View = 'elenco' | 'mese' | 'settimana' | 'giorno';
export const VIEWS: View[] = ['elenco', 'mese', 'settimana', 'giorno'];

export const asView = (v: string | null): View =>
	VIEWS.includes(v as View) ? (v as View) : 'elenco';

export const iso = (d: Date) =>
	`${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/** Il giorno chiesto (`AAAA-MM-GG`), oggi se manca o non vale. */
export function day(asked: string | null): Date {
	const d = asked ? new Date(`${asked}T12:00:00`) : new Date();
	const ok = Number.isNaN(d.getTime()) ? new Date() : d;
	return new Date(ok.getFullYear(), ok.getMonth(), ok.getDate());
}

const plus = (d: Date, days: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + days);
/** Il lunedì della settimana che contiene il giorno. */
export const monday = (d: Date) => plus(d, -((d.getDay() + 6) % 7));

/** Il periodo da mostrare: il mese va da lunedì a domenica, per righe intere. */
export function range(view: View, d: Date): { from: Date; to: Date } {
	if (view === 'giorno') return { from: d, to: plus(d, 1) };
	if (view === 'mese') {
		const first = new Date(d.getFullYear(), d.getMonth(), 1);
		const next = new Date(d.getFullYear(), d.getMonth() + 1, 1);
		return { from: monday(first), to: plus(monday(plus(next, -1)), 7) };
	}
	const from = monday(d);
	return { from, to: plus(from, 7) };
}

/** Il giorno di riferimento un periodo avanti o indietro. */
export function shift(view: View, d: Date, step: number): Date {
	if (view === 'giorno') return plus(d, step);
	if (view === 'mese') return new Date(d.getFullYear(), d.getMonth() + step, 1);
	return plus(d, 7 * step);
}

/** I giorni del periodo, uno per uno. */
export function days(from: Date, to: Date): Date[] {
	const out: Date[] = [];
	for (let d = from; d < to; d = plus(d, 1)) out.push(d);
	return out;
}
