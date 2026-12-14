/**
 * Il calendario delle prenotazioni, senza testi: le voci (una prenotazione, o un turno coi posti
 * negli spazi condivisi), le colonne delle voci che si sovrappongono, i turni liberi delle fasce
 * d'apertura e le ore da mostrare. I testi li mettono i componenti di `prenotazioni/`.
 */

/** Le viste del calendario (`?vista=`); senza, la tabella. */
export const CAL_VIEWS = ['giorno', 'settimana', 'mese'] as const;
export type CalView = (typeof CAL_VIEWS)[number];
export const calView = (v: string | null): CalView | null =>
	CAL_VIEWS.includes(v as CalView) ? (v as CalView) : null;

/** Una fascia d'apertura di uno spazio in un giorno (`GET /bookable-spaces/hours`). */
export type Hours = {
	space_id: string;
	day: string;
	from: string;
	to: string;
	slot_minutes: number;
	capacity?: number | null;
	all_day: boolean;
};

type BookingLike = {
	space_id: string;
	starts_at: string;
	ends_at: string;
	status: string;
	party_size: number;
};

/** Gli stati che tengono il posto. */
export const HOLDING = ['held', 'pending', 'confirmed'];

/** Un turno di uno spazio coi posti: quanti presi su quanti, quanti in lista d'attesa. */
export type SeatSlot<T> = {
	space_id: string;
	starts_at: string;
	ends_at: string;
	seats: number;
	capacity: number;
	waitlist: number;
	bookings: T[];
};

export type Item<T> = { booking: T; slot?: never } | { slot: SeatSlot<T>; booking?: never };

const pad = (n: number) => String(n).padStart(2, '0');
/** Il giorno locale di un istante, `AAAA-MM-GG`. */
export const dayOf = (at: string | Date) => {
	const d = new Date(at);
	return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
};

/** I minuti da mezzanotte di un'ora `HH:MM`. */
export const minutes = (hhmm: string) => {
	const [h, m] = hhmm.split(':').map(Number);
	return h * 60 + m;
};

/** `HH:MM` dai minuti da mezzanotte. */
export const hhmm = (min: number) => `${pad(Math.floor(min / 60))}:${pad(min % 60)}`;

/** I minuti da mezzanotte di un istante dentro il giorno; prima è 0, dopo 1440. */
export function minuteIn(at: string, day: string): number {
	const d = new Date(at);
	const own = dayOf(d);
	if (own < day) return 0;
	if (own > day) return 1440;
	return d.getHours() * 60 + d.getMinutes();
}

/** I posti di un turno: quelli della fascia che lo contiene, o quelli dello spazio. */
export function capacityAt(
	hours: Hours[],
	space: { id: string; shared_capacity?: number | null },
	at: string
): number | null {
	if (space.shared_capacity == null) return null;
	const day = dayOf(at);
	const min = minuteIn(at, day);
	const band = hours.find(
		(h) => h.space_id === space.id && h.day === day && minutes(h.from) <= min && min < minutes(h.to)
	);
	return band?.capacity ?? space.shared_capacity;
}

/**
 * Le voci del calendario in ordine d'inizio: negli spazi coi posti (eventi, sale condivise) le
 * prenotazioni dello stesso turno diventano una voce sola coi posti presi e la lista d'attesa;
 * altrove ogni prenotazione è una voce.
 */
export function itemsOf<T extends BookingLike>(
	bookings: T[],
	capacity: (b: T) => number | null
): Item<T>[] {
	const out: Item<T>[] = [];
	const slots = new Map<string, SeatSlot<T>>();
	for (const b of bookings) {
		const cap = capacity(b);
		if (cap == null) {
			out.push({ booking: b });
			continue;
		}
		const key = `${b.space_id}|${new Date(b.starts_at).getTime()}`;
		let slot = slots.get(key);
		if (!slot) {
			slot = { ...b, seats: 0, capacity: cap, waitlist: 0, bookings: [] };
			slots.set(key, slot);
			out.push({ slot });
		}
		if (b.ends_at > slot.ends_at) slot.ends_at = b.ends_at;
		if (HOLDING.includes(b.status)) slot.seats += b.party_size;
		if (b.status === 'waitlist') slot.waitlist += 1;
		slot.bookings.push(b);
	}
	return out.sort((a, b) => +new Date(startOf(a)) - +new Date(startOf(b)));
}

export const startOf = <T extends BookingLike>(i: Item<T>) => (i.booking ?? i.slot)!.starts_at;
export const endOf = <T extends BookingLike>(i: Item<T>) => (i.booking ?? i.slot)!.ends_at;
export const spaceOf = <T extends BookingLike>(i: Item<T>) => (i.booking ?? i.slot)!.space_id;

/**
 * Le colonne affiancate di voci che si sovrappongono (in minuti, già in ordine d'inizio): ogni
 * voce prende la prima colonna libera, e tutte quelle di un gruppo che si tocca hanno lo stesso
 * numero di colonne.
 */
export function lanes(spans: { start: number; end: number }[]): { lane: number; lanes: number }[] {
	const out = spans.map(() => ({ lane: 0, lanes: 1 }));
	let group: number[] = [];
	let ends: number[] = [];
	let groupEnd = -Infinity;
	const close = () => {
		for (const i of group) out[i].lanes = ends.length;
		group = [];
		ends = [];
	};
	spans.forEach((s, i) => {
		if (s.start >= groupEnd) close();
		let lane = ends.findIndex((e) => e <= s.start);
		if (lane < 0) lane = ends.push(0) - 1;
		ends[lane] = Math.max(s.end, s.start + 1);
		out[i].lane = lane;
		group.push(i);
		groupEnd = Math.max(groupEnd, s.end);
	});
	close();
	return out;
}

/** Gli inizi dei turni di una fascia, in minuti; la giornata intera è un turno solo. */
export function slotStarts(h: Hours): number[] {
	if (h.all_day) return [0];
	const [from, to, step] = [minutes(h.from), minutes(h.to), Math.max(5, h.slot_minutes)];
	const out: number[] = [];
	for (let at = from; at + step <= to; at += step) out.push(at);
	return out;
}

/** Le ore da mostrare: dalle fasce e dalle voci, almeno dalle 8 alle 20, ore intere. */
export function hourWindow(
	hours: Hours[],
	spans: { start: number; end: number }[]
): { from: number; to: number } {
	const starts = [
		...hours.filter((h) => !h.all_day).map((h) => minutes(h.from)),
		...spans.map((s) => s.start)
	];
	const ends = [
		...hours.filter((h) => !h.all_day).map((h) => minutes(h.to)),
		...spans.map((s) => s.end)
	];
	return {
		from: Math.max(0, Math.min(8, ...starts.map((m) => Math.floor(m / 60)))),
		to: Math.min(24, Math.max(20, ...ends.map((m) => Math.ceil(m / 60))))
	};
}

/** I colori degli spazi, nell'ordine degli spazi; chiari, col testo scuro sopra. */
const PALETTE = [
	'var(--chart-3)',
	'var(--chart-2)',
	'var(--chart-4)',
	'var(--chart-1)',
	'var(--chart-5)',
	'#f3dc8f',
	'#a6dedb',
	'#d8c3a8'
];
export const colorOf = (index: number) => PALETTE[(index < 0 ? 0 : index) % PALETTE.length];

/** Le prenotazioni che si spostano: aperte e non ancora iniziate (il server ricontrolla). */
export const movable = (b: { status: string; starts_at: string }, now = new Date()) =>
	['held', 'pending', 'confirmed', 'waitlist'].includes(b.status) && new Date(b.starts_at) > now;

/** Perché una voce del calendario non si trascina. */
export type Undraggable = 'started' | 'closed' | 'all_day' | 'shared';

/**
 * Cosa si trascina di una voce: la sua prenotazione, anche quella sola di un turno coi posti, o
 * perché non si può. Un turno con più prenotazioni non si sposta in blocco: una alla volta.
 */
export function dragOf<T extends { status: string; starts_at: string; ends_at: string }>(
	i: Item<T>,
	allDay: (from: string, to: string) => boolean,
	now = new Date()
): { booking: T; reason?: never } | { booking?: never; reason: Undraggable } {
	const open = i.booking
		? [i.booking]
		: i.slot!.bookings.filter((b) => [...HOLDING, 'waitlist'].includes(b.status));
	if (open.length > 1) return { reason: 'shared' };
	const b = open[0] ?? i.booking;
	if (!b) return { reason: 'closed' };
	if (allDay(b.starts_at, b.ends_at)) return { reason: 'all_day' };
	if (movable(b, now)) return { booking: b };
	return { reason: [...HOLDING, 'waitlist'].includes(b.status) ? 'started' : 'closed' };
}

/** Un intervallo in minuti da mezzanotte. */
export type Span = { start: number; end: number };

/** I turni delle fasce a orario, in ordine d'inizio. */
export const slotsOf = (bands: Hours[]): Span[] =>
	bands
		.filter((h) => !h.all_day)
		.flatMap((h) =>
			slotStarts(h).map((start) => ({ start, end: start + Math.max(5, h.slot_minutes) }))
		)
		.sort((a, b) => a.start - b.start);

const nearest = (list: number[], min: number) =>
	list.reduce((a, b) => (Math.abs(b - min) < Math.abs(a - min) ? b : a));

/** Quanti turni di fila coprono esattamente `start`–`end`; `null` se non coincidono coi turni. */
export function runLength(slots: Span[], start: number, end: number): number | null {
	let [at, n] = [start, 0];
	while (at < end) {
		const s = slots.find((x) => x.start === at);
		if (!s) return null;
		[at, n] = [s.end, n + 1];
	}
	return at === end && n > 0 ? n : null;
}

/** Dove va trascinata: l'inizio sul turno più vicino (fuori dalle fasce al quarto d'ora), la stessa durata. */
export function moveTo(slots: Span[], min: number, duration: number) {
	const start = slots.length
		? nearest(
				slots.map((s) => s.start),
				min
			)
		: Math.round(min / 15) * 15;
	return { start, end: start + duration, slots: runLength(slots, start, start + duration) };
}

/** Allungata o accorciata dal fondo: la fine sul turno di fila più vicino, almeno uno. */
export function resizeTo(slots: Span[], start: number, min: number, end: number) {
	const ends: number[] = [];
	for (let s = slots.find((x) => x.start === start); s; s = slots.find((x) => x.start === s!.end))
		ends.push(s.end);
	if (!ends.length) return { start, end, slots: null };
	const to = nearest(ends, min);
	return { start, end: to, slots: ends.indexOf(to) + 1 };
}

/** Perché lì non va: passato, fuori dalle fasce (`closed`), occupato o senza più posti (`busy`). */
export type DropProblem = 'past' | 'closed' | 'busy';

/**
 * Cosa non va nel posto d'arrivo: già passato, turni che non coincidono con le fasce, o altre
 * prenotazioni che si sovrappongono (con i posti: oltre la capienza). Il server ricontrolla.
 */
export function dropProblem(
	target: Span & { slots: number | null; past: boolean },
	others: (Span & { party: number })[],
	party: number,
	capacity: number | null
): DropProblem | null {
	if (target.past) return 'past';
	if (target.slots == null) return 'closed';
	const over = others.filter((o) => o.start < target.end && target.start < o.end);
	const full =
		capacity == null ? over.length > 0 : over.reduce((s, o) => s + o.party, 0) + party > capacity;
	return full ? 'busy' : null;
}

/** L'istante di un giorno `AAAA-MM-GG` ai minuti dati, in ora locale. */
export const instantAt = (day: string, min: number) => new Date(`${day}T${hhmm(min)}:00`);

/** Dove arriva una prenotazione trascinata in un altro spazio o giorno, e cosa non va. */
export type Landing = {
	space_id: string;
	starts_at: string;
	ends_at: string;
	slots: number;
	problem: DropProblem | null;
};

/**
 * Una prenotazione trascinata in `space` il giorno `day`, allo stesso orario: i turni delle fasce
 * di quel giorno, le altre prenotazioni che tengono il posto lì (la lista d'attesa non ne prende),
 * i posti se lo spazio li ha. `capacity` sono i posti dello spazio (`null` = esclusivo).
 */
export function landingAt<T extends BookingLike & { id: string }>(
	b: T,
	space: string,
	day: string,
	hours: Hours[],
	items: Item<T>[],
	capacity: number | null,
	now = new Date()
): Landing {
	const own = dayOf(b.starts_at);
	const [start, end] = [minuteIn(b.starts_at, own), minuteIn(b.ends_at, own)];
	const bands = hours.filter((h) => h.space_id === space && h.day === day);
	const slots = runLength(slotsOf(bands), start, end);
	const others =
		b.status === 'waitlist'
			? []
			: items
					.filter((i) => spaceOf(i) === space && dayOf(startOf(i)) === day)
					.flatMap((i) => (i.booking ? [i.booking] : i.slot!.bookings))
					.filter((o) => o.id !== b.id && HOLDING.includes(o.status))
					.map((o) => ({
						start: minuteIn(o.starts_at, day),
						end: minuteIn(o.ends_at, day),
						party: o.party_size
					}));
	const at = instantAt(day, start);
	return {
		space_id: space,
		starts_at: at.toISOString(),
		ends_at: instantAt(day, end).toISOString(),
		slots: slots ?? 0,
		problem: dropProblem(
			{ start, end, slots, past: at <= now },
			others,
			b.party_size,
			capacity == null ? null : (bands[0]?.capacity ?? capacity)
		)
	};
}
