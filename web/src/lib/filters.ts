/**
 * I filtri delle liste come dati (campo, operatore, valore), letti e scritti nell'indirizzo della
 * pagina: si condividono col link e il tasto indietro li ripristina. Una modalità testuale
 * potrà produrre gli stessi dati più avanti.
 */

import { goto } from '$app/navigation';
import { page } from '$app/state';
import { api } from '#lib/api.js';

/** I parametri dell'indirizzo, anche quelli in sola lettura di `page.url`. */
export type Params = { get(name: string): string | null; toString(): string };

export type FilterOption = { value: string; label: string };

export type FilterField = {
	/** Il parametro dell'indirizzo (per gli intervalli, la radice se `params` manca). */
	key: string;
	label: string;
	/** L'icona Lucide del campo nel pannello del filtro. */
	icon?: import('svelte').Component;
	/** Il gruppo del campo nel pannello (es. Anagrafica, Pagamenti), quando i campi sono tanti. */
	group?: string;
	kind: 'select' | 'multi' | 'date-range' | 'amount-range' | 'bool';
	options?: FilterOption[];
	/** Il valore può mancare: fra le scelte c'è «Nessuno» (`NONE`), le righe che non ce l'hanno. */
	nullable?: boolean;
	/** Gli intervalli usano due parametri: per esempio `['dal', 'al']`. */
	params?: [string, string];
	/** Un valore che c'è sempre (es. il periodo dell'anno): il filtro non si toglie, si cambia. */
	fixed?: boolean;
	/** Il valore quando l'indirizzo non ne ha (es. l'anno in corso). Nei filtri rapidi, «Tutti» scrive `tutti`. */
	default?: string[];
};

export type Filter = {
	field: string;
	op: 'eq' | 'in' | 'between' | 'is';
	/** Per gli intervalli `[da, a]`, una parte può essere vuota. */
	value: string[];
};

/** La scelta «Nessuno» nell'indirizzo: le righe senza un valore. */
export const NONE = 'nessuno';

/**
 * I filtri chiesti vuoti nella query dell'API: i parametri che valgono `NONE` diventano
 * `empty=nome,nome`. La ricerca (`q`) resta un testo: si può cercare «nessuno».
 */
export function emptyParams(query: URLSearchParams): URLSearchParams {
	const none = ([k, v]: [string, string]) => v === NONE && k !== 'q';
	const names = [...query].filter(none).map(([k]) => k);
	const next = new URLSearchParams([...query].filter((e) => !none(e)));
	if (names.length) next.set('empty', names.join(','));
	return next;
}

/** Il filtro `want` dell'indirizzo su una riga già caricata, col suo valore (o i suoi valori). */
export function passes(want: string | null, have: string | string[] | null | undefined): boolean {
	if (!want) return true;
	if (want === NONE) return !have?.length;
	return Array.isArray(have) ? have.includes(want) : have === want;
}

const rangeParams = (f: FilterField): [string, string] => f.params ?? [`${f.key}_da`, `${f.key}_a`];

/** I parametri dell'indirizzo che appartengono a un campo. */
export const paramsOf = (f: FilterField): string[] =>
	f.kind === 'date-range' || f.kind === 'amount-range' ? rangeParams(f) : [f.key];

export function readFilters(fields: FilterField[], params: Params): Filter[] {
	return fields.flatMap((f): Filter[] => {
		if (f.kind === 'date-range' || f.kind === 'amount-range') {
			const value = rangeParams(f).map((p, i) => params.get(p) ?? f.default?.[i] ?? '');
			return value.some(Boolean) ? [{ field: f.key, op: 'between', value }] : [];
		}
		const raw = params.get(f.key) ?? f.default?.[0];
		if (!raw) return [];
		if (f.kind === 'multi') return [{ field: f.key, op: 'in', value: raw.split(',') }];
		return [{ field: f.key, op: f.kind === 'bool' ? 'is' : 'eq', value: [raw] }];
	});
}

/** Scrive un filtro (o lo toglie, con `value` vuoto) su una copia dei parametri. */
export function writeFilter(params: Params, f: FilterField, value: string[]): URLSearchParams {
	const next = new URLSearchParams(params.toString());
	const names = paramsOf(f);
	if (names.length === 2) {
		names.forEach((p, i) => (value[i] ? next.set(p, value[i]) : next.delete(p)));
	} else if (value.filter(Boolean).length) {
		next.set(f.key, value.filter(Boolean).join(','));
	} else {
		next.delete(f.key);
	}
	next.delete('pagina');
	return next;
}

/** Il testo del chip: "Conto: Cassa", "Periodo: 1 gen 2026 – 31 dic 2026". */
export function describe(
	f: FilterField,
	filter: Filter,
	fmt: { date: (iso: string) => string; money: (v: string) => string; yes: string; no: string }
): string {
	const label = (v: string) => f.options?.find((o) => o.value === v)?.label ?? v;
	switch (f.kind) {
		case 'date-range':
		case 'amount-range': {
			const show = f.kind === 'date-range' ? fmt.date : fmt.money;
			const [a, b] = filter.value;
			return a && b ? `${show(a)} – ${show(b)}` : a ? `≥ ${show(a)}` : `≤ ${show(b)}`;
		}
		case 'bool':
			return filter.value[0] === '1' ? fmt.yes : fmt.no;
		default:
			return filter.value.map(label).join(', ');
	}
}

/** I parametri senza filtri, ricerca e filtri rapidi (i campi fissi restano). */
export function cleared(params: Params, fields: FilterField[], extra: string[] = []) {
	let next = new URLSearchParams(params.toString());
	for (const f of fields.filter((f) => !f.fixed)) next = writeFilter(next, f, []);
	for (const k of extra) next.delete(k);
	return next;
}

/**
 * «Cancella filtri» di un elenco: toglie dall'indirizzo i filtri (non i fissi) e i parametri
 * `extra`, imposta quelli di `set` (un filtro che non si toglie ma si allarga) e resta sulla pagina.
 */
export function clearFilters(
	fields: FilterField[],
	extra: string[] = [],
	set: Record<string, string> = {}
) {
	const next = cleared(page.url.searchParams, fields, extra);
	for (const [k, v] of Object.entries(set)) next.set(k, v);
	// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
	return goto(`${page.url.pathname}?${next}`, { reset: false });
}

/** C'è almeno un filtro che si può togliere (o una ricerca, o un filtro rapido). */
export const filtering = (params: Params, fields: FilterField[], extra: string[] = []) =>
	fields.some((f) => !f.fixed && paramsOf(f).some((p) => params.get(p))) ||
	extra.some((k) => params.get(k));

/**
 * L'ordine delle colonne dall'indirizzo (`?ordine=campo` o `-campo`) nel valore `sort` dell'API,
 * coi nomi di `names`: `-date`, oppure '' per un campo che non c'è.
 */
export function sortParam(params: Params, names: Record<string, string>): string {
	const raw = params.get('ordine') ?? '';
	const key = names[raw.replace(/^-/, '')];
	return key ? `${raw.startsWith('-') ? '-' : ''}${key}` : '';
}

/** Le scelte di righe per pagina negli elenchi paginati (`?righe=`). */
export const PAGE_SIZES = [25, 50, 100] as const;
/** Il massimo di righe per pagina che l'API accetta (`MAX_PER_PAGE`). */
const MAX_PER_PAGE = 200;

/**
 * Pagina e righe per pagina dall'indirizzo (`?pagina=`, `?righe=`), nei nomi dell'API
 * (`page`, `per_page`), da aggiungere alla query: `&page=2&per_page=50`.
 */
export function pageParams(url: URL): string {
	const page = Number(url.searchParams.get('pagina'));
	const size = Number(url.searchParams.get('righe'));
	return (
		(page > 1 ? `&page=${page}` : '') +
		((PAGE_SIZES as readonly number[]).includes(size) ? `&per_page=${size}` : '')
	);
}

/**
 * Tutte le righe di un elenco a pagine dell'API (`path` con i suoi filtri, senza `page` né
 * `per_page`): per le azioni su tutti i filtrati, non solo sulla pagina che si vede.
 */
export async function allPages<T>(path: string, init: { fetch?: typeof fetch } = {}): Promise<T[]> {
	const sep = path.includes('?') ? '&' : '?';
	const rows: T[] = [];
	for (let page = 1; ; page++) {
		const p = await api<{ items: T[]; total: number }>(
			`${path}${sep}page=${page}&per_page=${MAX_PER_PAGE}`,
			init
		);
		rows.push(...p.items);
		if (p.items.length < MAX_PER_PAGE || rows.length >= p.total) return rows;
	}
}
