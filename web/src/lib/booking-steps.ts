/**
 * La prenotazione a passi (pagina pubblica, widget e portale), senza testi: quali passi servono,
 * quale si mostra dall'URL, cosa manca in ogni passo e la bozza da conservare in `sessionStorage`
 * per ritrovarla ricaricando. I testi e il disegno li mette `booking-steps.svelte`.
 */

export type Step = 'when' | 'who' | 'details' | 'confirm';

const ORDER: Step[] = ['when', 'who', 'details', 'confirm'];

/** Il parametro dell'URL col passo, e il nome del passo lì (solo il passo: mai dati personali). */
export const STEP_PARAM = 'passo';
const SLUGS: Record<Step, string> = {
	when: 'quando',
	who: 'chi',
	details: 'dati',
	confirm: 'riepilogo'
};
export const stepSlug = (s: Step) => SLUGS[s];
export const stepOfSlug = (slug: string | null): Step | null =>
	ORDER.find((s) => SLUGS[s] === slug) ?? null;

/** I passi che servono, nell'ordine: «Quando» se c'è qualcosa da scegliere, «Chi» se c'è da
 * dire quante persone o chi, «Dati» se c'è qualcosa da chiedere; il riepilogo sempre. */
export function stepsFor(o: { when: boolean; who: boolean; details: boolean }): Step[] {
	return ORDER.filter(
		(s) => (s !== 'when' || o.when) && (s !== 'who' || o.who) && (s !== 'details' || o.details)
	);
}

/** Il passo da mostrare: quello chiesto se c'è, altrimenti il primo che viene dopo nell'ordine
 * (un passo che non serve più si salta), o il primo. */
export function stepShown(wanted: Step | null, steps: Step[]): Step {
	if (!wanted) return steps[0];
	const from = ORDER.indexOf(wanted);
	return steps.find((s) => ORDER.indexOf(s) >= from) ?? steps[steps.length - 1];
}

/** Il primo passo prima di `step` (o lui stesso) che ha ancora qualcosa che manca: lì si torna. */
export function firstBlocked(
	step: Step,
	steps: Step[],
	blocked: (s: Step) => boolean
): Step | null {
	return steps.slice(0, steps.indexOf(step) + 1).find(blocked) ?? null;
}

/* ---- cosa manca in un passo ---- */

/** Cosa manca, per chiave: `slot`, `party`, `tickets`, `first_name`, `last_name`, `email`,
 * `answers.<campo>`, `people.<n>.first|last|number|answers.<campo>` (0 è chi prenota),
 * `person_id` (nel portale, un minore per cui chi prenota non firma), `consents.<persona>.<informativa>`
 * e `declaration`. Il valore è il codice del problema: `required`, `email`, `range`, `pick`,
 * `guardian`. */
export type Issues = Record<string, 'required' | 'email' | 'range' | 'pick' | 'guardian'>;

type Field = { key: string; required?: boolean; scope?: string | null };
type Named = { first: string; last: string; answers: Record<string, unknown> };
type Mate = Named & { who: string; number: number | null };

export type BookingState = {
	picked: string | null;
	party: number | null;
	partyMin: number;
	partyMax: number | null;
	/** Le tariffe scelte, se lo spazio ha un tariffario (allora le persone sono la loro somma). */
	tickets: { code: string; quantity: number | null }[] | null;
	form: { attendees: boolean; fields: Field[] };
	/** Il nome di chi prenota si scrive qui (pagina pubblica); nel portale è la persona scelta. */
	bookerNamed: boolean;
	booker: Named;
	companions: Mate[];
	answers: Record<string, unknown>;
	/** Nome, cognome ed email di chi prenota senza accesso; `null` nel portale. */
	contact: { first: string; last: string; email: string } | null;
	/** Nel portale, per i minori della prenotazione: c'è qualcuno per cui chi prenota non firma, i
	 * consensi obbligatori da dare (`<persona>.<informativa>` → dato) e la dichiarazione sull'altro
	 * tutore (`null` se non serve). Assente fuori dal portale. */
	guardian?: { unsigned: boolean; consents: Record<string, boolean>; declaration: boolean | null };
};

/** Quel che il portale sa dei minori della famiglia per uno spazio (`BookingNeeds` dell'API). */
type Needs = {
	guardian_signature_rule: string;
	notices: { id: string; guardian_signature_rule: string }[];
	minors: {
		person_id: string;
		can_sign: boolean;
		other_guardian: boolean;
		missing_notices: string[];
	}[];
};

/** Cosa chiedere a chi prenota dal portale per i minori fra `people` (chi prenota e i familiari
 * che partecipano), con le stesse regole del server: i minori per cui non può firmare, i consensi
 * obbligatori che mancano (i minori stessi in `minors`), la dichiarazione se lo spazio o un'informativa la chiedono e c'è un
 * altro tutore, e se la prenotazione aspetterà la firma dell'altro tutore (`both`). */
export function guardianAsk(needs: Needs | null, people: string[]) {
	const minors = (needs?.minors ?? []).filter((x) => people.includes(x.person_id));
	const rule = needs?.guardian_signature_rule ?? 'one';
	const ruleOf = (id: string) => needs?.notices.find((n) => n.id === id)?.guardian_signature_rule;
	return {
		minors: minors.map((x) => x.person_id),
		unsigned: minors.filter((x) => !x.can_sign).map((x) => x.person_id),
		consents: minors.flatMap((x) =>
			x.missing_notices.map((notice) => ({ person: x.person_id, notice }))
		),
		declaration: minors.some(
			(x) =>
				x.other_guardian &&
				(rule === 'one_with_declaration' ||
					x.missing_notices.some((id) => ruleOf(id) === 'one_with_declaration'))
		),
		awaiting: rule === 'both' && minors.some((x) => x.other_guardian)
	};
}

const blank = (v: unknown) =>
	v === undefined || v === null || v === false || (typeof v === 'string' && v.trim() === '');
const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
const inRange = (n: number | null, min: number, max: number | null) =>
	n != null && Number.isInteger(n) && n >= min && (max == null || n <= max);

function missingAnswers(fields: Field[], answers: Record<string, unknown>, prefix: string) {
	const out: Issues = {};
	for (const f of fields)
		if (f.required && blank(answers[f.key])) out[`${prefix}${f.key}`] = 'required';
	return out;
}

/** Cosa manca nel passo, vuoto se si può andare avanti. */
export function issuesOf(step: Step, s: BookingState): Issues {
	const out: Issues = {};
	if (step === 'when') {
		if (!s.picked) out.slot = 'pick';
	} else if (step === 'who') {
		if (s.tickets) {
			const sum = s.tickets.reduce((n, t) => n + (Number(t.quantity) || 0), 0);
			if (!inRange(sum, s.partyMin, s.partyMax)) out.tickets = 'range';
		} else if (!inRange(s.party, s.partyMin, s.partyMax)) out.party = 'range';
		if (s.form.attendees) {
			const each = s.form.fields.filter((f) => f.scope === 'attendee');
			if (s.bookerNamed) {
				if (blank(s.booker.first)) out['people.0.first'] = 'required';
				if (blank(s.booker.last)) out['people.0.last'] = 'required';
			}
			Object.assign(out, missingAnswers(each, s.booker.answers, 'people.0.answers.'));
			s.companions.forEach((c, i) => {
				const p = `people.${i + 1}.`;
				if ((c.who === 'guest' || c.who === 'member') && blank(c.first))
					out[`${p}first`] = 'required';
				if (c.who === 'guest' && blank(c.last)) out[`${p}last`] = 'required';
				Object.assign(out, missingAnswers(each, c.answers, `${p}answers.`));
			});
		}
		if (s.guardian?.unsigned) out.person_id = 'guardian';
		// un socio si riconosce da tessera e cognome, con o senza i nomi del modulo
		s.companions.forEach((c, i) => {
			if (c.who !== 'member') return;
			const p = `people.${i + 1}.`;
			if (!inRange(c.number, 1, null)) out[`${p}number`] = 'required';
			if (blank(c.last)) out[`${p}last`] = 'required';
		});
	} else if (step === 'details') {
		if (s.contact) {
			if (blank(s.contact.first)) out.first_name = 'required';
			if (blank(s.contact.last)) out.last_name = 'required';
			if (blank(s.contact.email)) out.email = 'required';
			else if (!EMAIL.test(s.contact.email.trim())) out.email = 'email';
		}
		const order = s.form.fields.filter((f) => (f.scope ?? 'order') === 'order');
		Object.assign(out, missingAnswers(order, s.answers, 'answers.'));
		for (const [key, given] of Object.entries(s.guardian?.consents ?? {}))
			if (!given) out[`consents.${key}`] = 'required';
		if (s.guardian?.declaration === false) out.declaration = 'required';
	}
	return out;
}

/** L'`id` del controllo di una chiave di `issuesOf` nella pagina: `party` e `tickets` col loro
 * `id`, i recapiti, la persona scelta (`-who`), i consensi (`-consent-<persona>-<informativa>`) e
 * la dichiarazione con `contact` davanti (`pb-first-name`), le persone e i campi dell'ordine come
 * li chiama `party-people.svelte` (chi prenota è `-0-`, gli altri da `-2-`, l'ospite ha
 * `-guest-last`). Una chiave senza controllo (`slot`) resta com'è. */
export function controlId(
	key: string,
	ids: { party: string; tickets: string; people: string; contact: string },
	companions: { who: string }[]
): string {
	if (key === 'party') return ids.party;
	if (key === 'tickets') return ids.tickets;
	if (['first_name', 'last_name', 'email'].includes(key))
		return `${ids.contact}-${key.replace('_', '-')}`;
	if (key === 'person_id') return `${ids.contact}-who`;
	if (key === 'declaration') return `${ids.contact}-declaration`;
	if (key.startsWith('consents.'))
		return `${ids.contact}-consent-${key.slice('consents.'.length).replace('.', '-')}`;
	if (key.startsWith('answers.')) return `${ids.people}-${key.slice('answers.'.length)}`;
	const person = /^people\.(\d+)\.(.+)$/.exec(key);
	if (!person) return key;
	const i = Number(person[1]);
	const rest = person[2];
	const n = i === 0 ? 0 : i + 1;
	if (rest.startsWith('answers.')) return `${ids.people}-${n}-${rest.slice('answers.'.length)}`;
	if (rest === 'last' && companions[i - 1]?.who === 'guest') return `${ids.people}-${n}-guest-last`;
	return `${ids.people}-${n}-${rest}`;
}

/* ---- la bozza ---- */

const VERSION = 1;

/** La chiave della bozza: gli spazi della pagina (uno, o tutti quelli fra cui si sceglie). */
export const draftKey = (spaces: string[]) => `prenotazione:${[...spaces].sort().join(',')}`;

type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

export function saveDraft(store: Store, key: string, draft: Record<string, unknown>) {
	try {
		store.setItem(key, JSON.stringify({ v: VERSION, draft }));
	} catch {
		// spazio pieno o storage spento: si perde solo la comodità di ritrovarla
	}
}

/** La bozza salvata, o `null` se non c'è, è rovinata o è di un'altra versione. Solo i campi coi
 * tipi di `shape` (una bozza d'esempio): il resto si scarta. Gli elenchi non si guardano dentro:
 * la bozza la scrive solo questa pagina, nello stesso sito. */
export function loadDraft<T extends Record<string, unknown>>(
	store: Store,
	key: string,
	shape: T
): Partial<T> | null {
	let parsed: unknown;
	try {
		parsed = JSON.parse(store.getItem(key) ?? 'null');
	} catch {
		return null;
	}
	if (!parsed || typeof parsed !== 'object') return null;
	const { v, draft } = parsed as { v?: unknown; draft?: unknown };
	if (v !== VERSION || !draft || typeof draft !== 'object') return null;
	const out: Partial<T> = {};
	for (const [k, example] of Object.entries(shape) as [keyof T & string, unknown][]) {
		const value = (draft as Record<string, unknown>)[k];
		if (value === undefined) continue;
		// `null` nell'esempio vuol dire testo o niente (es. l'orario scelto)
		const ok =
			example === null
				? value === null || typeof value === 'string'
				: Array.isArray(example)
					? Array.isArray(value)
					: value !== null && typeof value === typeof example;
		if (ok) out[k] = value as T[typeof k];
	}
	return out;
}

export function clearDraft(store: Store, key: string) {
	try {
		store.removeItem(key);
	} catch {
		// niente da togliere
	}
}
