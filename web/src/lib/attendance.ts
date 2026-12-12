/**
 * Le presenze di un'iscrizione, lezione per lezione: in che situazione è ogni lezione, il
 * riepilogo per stato, i filtri e le sigle degli stati (il colore non basta da solo).
 */

export type AttendanceState = {
	code: string;
	label: string;
	counts_as_present: boolean;
	counts_as_absence: boolean;
};

export type Lesson = {
	id: string;
	starts_at: string;
	/** La lezione si svolge (o è da registrare); falso = annullata, festività… */
	active: boolean;
	status?: string | null;
};

/** Segnata, da segnare (passata e senza presenza), in programma (futura), non svolta. */
export type Kind = 'marked' | 'unmarked' | 'planned' | 'cancelled';

export const kindOf = (l: Lesson, now: Date): Kind =>
	!l.active
		? 'cancelled'
		: l.status
			? 'marked'
			: new Date(l.starts_at) > now
				? 'planned'
				: 'unmarked';

export type Summary = {
	/** Le lezioni svolte finora: segnate o da segnare. */
	held: number;
	/** Per stato, nell'ordine del tipo di offerta; poi i codici che il tipo non ha più. */
	states: { code: string; label: string; count: number; percent: number }[];
	unmarked: number;
	planned: number;
	cancelled: number;
};

export function summarize(lessons: Lesson[], states: AttendanceState[], now: Date): Summary {
	const kinds = lessons.map((l) => kindOf(l, now));
	const count = (k: Kind) => kinds.filter((x) => x === k).length;
	const held = count('marked') + count('unmarked');
	const codes = [
		...states.map((s) => s.code),
		...new Set(
			lessons.flatMap((l) =>
				l.status && !states.some((s) => s.code === l.status) ? [l.status] : []
			)
		)
	];
	return {
		held,
		states: codes.map((code) => {
			const n = lessons.filter((l) => l.active && l.status === code).length;
			return {
				code,
				label: states.find((s) => s.code === code)?.label ?? code,
				count: n,
				percent: held ? Math.round((n / held) * 100) : 0
			};
		}),
		unmarked: count('unmarked'),
		planned: count('planned'),
		cancelled: count('cancelled')
	};
}

/** Il tono di uno stato: presente, assente, o altro (giustificato…). */
export const toneOf = (s: AttendanceState | undefined): 'success' | 'danger' | 'warning' =>
	s?.counts_as_present ? 'success' : s?.counts_as_absence ? 'danger' : 'warning';

/**
 * Le sigle degli stati, dalle iniziali delle parole (Presente P, Assente giustificato AG), al
 * massimo due lettere; se è già presa, le prime due lettere (Anwesend A, Abwesend AB), poi un
 * numero.
 */
export function initials(states: AttendanceState[]): Record<string, string> {
	const out: Record<string, string> = {};
	const used = new Set<string>();
	for (const s of states) {
		const label = s.label.trim() || s.code;
		const words = label.split(/\s+/);
		const first = words
			.map((w) => w[0])
			.join('')
			.slice(0, 2)
			.toUpperCase();
		const two = label.replace(/\s+/g, '').slice(0, 2).toUpperCase();
		let sigla = [first, two].find((c) => !used.has(c)) ?? first;
		for (let i = 2; used.has(sigla); i++) sigla = `${first.slice(0, 1)}${i}`;
		used.add(sigla);
		out[s.code] = sigla;
	}
	return out;
}

/** Il giorno locale `AAAA-MM-GG` di un istante. */
export const dayOf = (at: string) => new Date(at).toLocaleDateString('sv');

/**
 * I filtri della tabella: periodo (`dal`/`al`, giorni inclusi) e stato, che è il codice di uno
 * stato di presenza oppure `da-segnare`, `in-programma`, `non-svolta`.
 */
export function filterLessons<T extends Lesson>(
	lessons: T[],
	f: { from?: string; to?: string; state?: string },
	now: Date
): T[] {
	const kinds: Record<string, Kind> = {
		'da-segnare': 'unmarked',
		'in-programma': 'planned',
		'non-svolta': 'cancelled'
	};
	return lessons.filter((l) => {
		const day = dayOf(l.starts_at);
		if (f.from && day < f.from) return false;
		if (f.to && day > f.to) return false;
		if (!f.state) return true;
		const kind = kinds[f.state];
		return kind ? kindOf(l, now) === kind : l.active && l.status === f.state;
	});
}
