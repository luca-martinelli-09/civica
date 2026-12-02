import type { Schemas } from '#lib/api.js';

/**
 * L'ingresso senza rete: le prenotazioni di oggi della lista scaricate finché c'è rete, i
 * passaggi fatti senza rete in coda sul telefono. Il controllo locale vede solo i passaggi di
 * questo dispositivo: due telefoni senza rete possono far entrare la stessa prenotazione, e al
 * ritorno della rete il secondo resta come passaggio doppio da guardare.
 */
export type Offline = {
	access: string;
	desk: Schemas['VolunteerDesk'];
	bookings: Record<string, { holder: string; people: number; detail: string; passed: boolean }>;
	queue: Schemas['OfflineScan'][];
};

// cambiata quando l'ingresso è passato dai biglietti alle prenotazioni
const KEY = 'ingresso-prenotazioni';
const DEVICE = 'ingresso-dispositivo';

export function load(): Offline | null {
	try {
		return JSON.parse(localStorage.getItem(KEY) ?? 'null') as Offline | null;
	} catch {
		return null;
	}
}

export function save(state: Offline | null) {
	try {
		if (state) localStorage.setItem(KEY, JSON.stringify(state));
		else localStorage.removeItem(KEY);
	} catch {
		// shortcut: senza spazio sul telefono l'ingresso lavora solo in rete
	}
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
