import type { Schemas } from '#lib/api.js';

/**
 * L'ingresso senza rete: le prenotazioni di oggi della lista scaricate finché c'è rete, i
 * passaggi fatti senza rete in coda sul telefono. Il controllo locale vede solo i passaggi di
 * questo dispositivo: due telefoni senza rete possono far entrare la stessa prenotazione, e al
 * ritorno della rete il secondo resta come passaggio doppio da guardare.
 */
export type Offline = {
	access: string;
	day?: string;
	rejected?: string[];
	desk: Schemas['VolunteerDesk'];
	bookings: Record<string, { holder: string; people: number; detail: string; passed: boolean }>;
	queue: Schemas['OfflineScan'][];
};

// cambiata quando l'ingresso è passato dai biglietti alle prenotazioni
const KEY = 'ingresso-prenotazioni';
const DEVICE = 'ingresso-dispositivo';

const LIST = KEY + '-lista';
const GRACE = 24 * 60 * 60 * 1000;

export function day(at: Date) {
	return at.toLocaleDateString('sv-SE', { timeZone: 'Europe/Rome' });
}
export function active(state: Offline, at: Date) {
	return at.getTime() < Date.parse(state.desk.valid_until);
}

// Dopo la scadenza serve solo il codice per sincronizzare, al massimo per altre 24 ore.
export function retained(state: Offline | null, at: Date): Offline | null {
	if (!state?.desk.allow_offline) return null;
	const desk = { ...state.desk, scan: null };
	if (active(state, at))
		return { ...state, desk, bookings: state.day === day(at) ? state.bookings : {} };
	if (
		!(at.getTime() < Date.parse(desk.valid_until) + GRACE) ||
		!(state.queue.length || state.rejected?.length)
	)
		return null;
	return { ...state, desk, access: state.queue.length ? state.access : '', bookings: {} };
}

export function load(): Offline | null {
	try {
		const state = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Offline | null;
		const list = JSON.parse(localStorage.getItem(LIST) ?? 'null');
		if (state && list?.access === state.access && list?.day === state.day)
			state.bookings = list.bookings;
		const kept = retained(state, new Date());
		save(kept);
		return kept;
	} catch {
		return null;
	}
}

export function save(state: Offline | null) {
	try {
		const kept = retained(state, new Date());
		if (kept) {
			const { bookings, ...rest } = kept;
			localStorage.setItem(KEY, JSON.stringify({ ...rest, bookings: {} }));
			if (Object.keys(bookings).length)
				localStorage.setItem(
					LIST,
					JSON.stringify({ access: kept.access, day: kept.day, bookings })
				);
			else localStorage.removeItem(LIST);
		} else {
			localStorage.removeItem(LIST);
			localStorage.removeItem(KEY);
		}
		return true;
	} catch {
		return false;
	}
}

export function synced(state: Offline, sent: Offline['queue'], results: string[]): Offline {
	if (
		results.length !== sent.length ||
		!results.every((r) => ['recorded', 'seen', 'duplicate', 'rejected'].includes(r))
	)
		return state;
	const rejected = sent.filter((_, i) => results[i] === 'rejected').map((scan) => scan.code);
	return {
		...state,
		queue: state.queue.slice(sent.length),
		rejected: [...(state.rejected ?? []), ...rejected]
	};
}

/** Un identificativo del telefono, lo stesso a ogni apertura. */
export function device(): string {
	try {
		let id = localStorage.getItem(DEVICE);
		if (!id) {
			id = crypto.randomUUID();
			localStorage.setItem(DEVICE, id);
		}
		return id;
	} catch {
		return 'senza-storage';
	}
}

export function fromList(rows: Schemas['OfflineBooking'][]): Offline['bookings'] {
	return Object.fromEntries(
		rows.map((b) => [
			b.code,
			{ holder: b.holder, people: b.people, detail: b.detail, passed: b.passed }
		])
	);
}

/** Il codice dal QR o scritto: anche il link della prenotazione, di cui conta l'ultimo pezzo. */
export const codeOf = (raw: string) =>
	(raw.trim().split('?')[0].split('/').pop() ?? '').toUpperCase();

/** Il controllo senza rete: segna il passaggio e lo mette in coda. Non cambia `state`. */
export function check(
	state: Offline,
	raw: string,
	at: Date
): { state: Offline; result: Schemas['ScanResult'] } {
	if (!active(state, at) || !state.desk.allow_offline || state.day !== day(at))
		return { state, result: { result: 'unknown' } };
	const code = codeOf(raw);
	const booking = state.bookings[code];
	if (!booking) {
		return { state, result: { result: 'unknown' } };
	}
	const known = { holder: booking.holder, people: booking.people, detail: booking.detail };
	if (booking.passed) {
		return { state, result: { result: 'already', ...known } };
	}
	return {
		state: {
			...state,
			bookings: { ...state.bookings, [code]: { ...booking, passed: true } },
			queue: [...state.queue, { code, at: at.toISOString() }],
			desk: { ...state.desk, passed: state.desk.passed + 1 }
		},
		result: { result: 'ok', ...known }
	};
}
