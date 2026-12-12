/**
 * Chi partecipa a una prenotazione, oltre a chi prenota: un ospite, un familiare (scelto fra le
 * persone del portale) o un socio dell'ente (numero di tessera e cognome). Ne escono i
 * `participants` per il server (familiari e soci, che possono avere la loro quota) e i nomi di
 * ognuno per il modulo, se lo spazio li chiede (`attendees`).
 */

export const GUEST = 'guest';
export const MEMBER = 'member';
/** Le persone di una prenotazione che si descrivono una per una, al più. */
export const PEOPLE_MAX = 30;

/** `who`: `GUEST`, `MEMBER` o l'id del familiare. */
export type Companion = {
	who: string;
	number: number | null;
	first: string;
	last: string;
	answers: Record<string, unknown>;
};

type Named = { first: string; last: string; answers: Record<string, unknown> };
type Relative = { id: string; first_name: string; last_name: string };

export const companion = (): Companion => ({
	who: GUEST,
	number: null,
	first: '',
	last: '',
	answers: {}
});

/** Gli altri per `party` persone in tutto: i primi restano, si aggiungono ospiti in fondo. Stesso
 * elenco se il numero non cambia. */
export function fit(list: Companion[], party: number): Companion[] {
	const n = Math.max(0, Math.min(Number(party) || 0, PEOPLE_MAX) - 1);
	if (list.length === n) return list;
	return [...list.slice(0, n), ...Array.from({ length: Math.max(0, n - list.length) }, companion)];
}

/** Un partecipante per il server (`ParticipantInput`). */
export type Participant = { person_id?: string; member_number?: number | null; last_name?: string };

/** I partecipanti per il server: familiari col loro id, soci con tessera e cognome; gli ospiti no. */
export const participantsOf = (list: Companion[]): Participant[] =>
	list.flatMap((c): Participant[] =>
		c.who === GUEST
			? []
			: c.who === MEMBER
				? [{ member_number: c.number, last_name: c.last.trim() }]
				: [{ person_id: c.who }]
	);

/** Nome, cognome e risposte di ognuno, chi prenota per primo; il familiare col suo nome. */
export function attendeesOf(booker: Named, list: Companion[], family: Relative[]) {
	const named = (first: string, last: string, answers: Record<string, unknown>) => ({
		first_name: first.trim(),
		last_name: last.trim(),
		answers
	});
	return [
		named(booker.first, booker.last, booker.answers),
		...list.map((c) => {
			const p = family.find((f) => f.id === c.who);
			return p ? named(p.first_name, p.last_name, c.answers) : named(c.first, c.last, c.answers);
		})
	];
}
