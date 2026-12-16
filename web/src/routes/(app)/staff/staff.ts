import { ApiError, type Schemas } from '#lib/api.js';
import { sortParam, type Params } from '#lib/filters.js';
import { m } from '#lib/paraglide/messages.js';
import { money } from '#lib/revenue.js';

/** Inquadramenti e compensi degli incarichi, per l'elenco, il modulo e la scheda della persona. */
export const classes: [string, () => string][] = [
	['sport_work', m.staff_sport_work],
	['volunteer', m.staff_volunteer],
	['occasional', m.staff_occasional],
	['employee', m.staff_employee],
	['vat', m.staff_vat]
];
export const classLabel = (c: string) => classes.find(([k]) => k === c)?.[1]() ?? c;
export type Rate = { kind?: string; amount_cents?: number } | null;
export const rateLabel = (r: Rate) =>
	!r?.kind
		? '—'
		: `${money(r.amount_cents ?? 0)} ${r.kind === 'hourly' ? m.staff_per_hour() : r.kind === 'per_lesson' ? m.staff_per_lesson() : m.staff_flat()}`;

/** I filtri dall'indirizzo nei nomi e nei valori dell'API. */
const FILTERS: [string, string][] = [
	['ruolo', 'role'],
	['inquadramento', 'classification'],
	['unita', 'section_id'],
	['cerca', 'q']
];
const RELATIONS: Record<string, string> = { 'in-corso': 'current', conclusi: 'ended' };
const LETTERS: Record<string, string> = { letta: 'read', inviata: 'sent', 'da-emettere': 'todo' };
/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = { persona: 'person', ruolo: 'role', dal: 'from' };

/** Filtri e ordine degli incarichi, per l'elenco a pagine e per «Seleziona tutti». */
export function engagementsQuery(url: { searchParams: Params }) {
	const p = url.searchParams;
	const query = new URLSearchParams();
	for (const [k, name] of FILTERS) if (p.get(k)) query.set(name, p.get(k)!);
	if (RELATIONS[p.get('rapporto') ?? '']) query.set('relation', RELATIONS[p.get('rapporto')!]);
	if (LETTERS[p.get('lettera') ?? '']) query.set('letter', LETTERS[p.get('lettera')!]);
	const sort = sortParam(p, SORTS);
	if (sort) query.set('sort', sort);
	return `/engagements?${query}`;
}

/** La lettera è già stata emessa, letta o no. */
export const isIssued = (e: Schemas['Engagement']) =>
	!!(e.letter_document_id || e.letter_acknowledged_at);

/** L'errore dell'API col suo dettaglio. */
export const failed = (e: unknown) =>
	e instanceof ApiError ? [e.message, e.detail].filter(Boolean).join(' · ') : m.error_internal();

/** Una chiamata per riga, in fila: le righe non riuscite e l'ultimo errore. */
export async function eachOne<T>(rows: T[], run: (row: T) => Promise<unknown>) {
	const out = { failed: [] as T[], last: '' };
	for (const row of rows) {
		try {
			await run(row);
		} catch (e) {
			out.failed.push(row);
			out.last = failed(e);
		}
	}
	return out;
}

/** Il mese scorso, primo e ultimo giorno. */
export function lastMonth() {
	const now = new Date();
	return {
		from: new Date(now.getFullYear(), now.getMonth() - 1, 1).toLocaleDateString('sv'),
		to: new Date(now.getFullYear(), now.getMonth(), 0).toLocaleDateString('sv')
	};
}
