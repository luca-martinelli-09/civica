import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	quando: 'when',
	spazio: 'space',
	persona: 'person',
	stato: 'status'
};

/**
 * Le prenotazioni del periodo scelto (da oggi per una settimana), a pagine, con filtri e ordine
 * dall'API; senza il filtro dello stato le annullate e rifiutate restano fuori.
 */
export const load: PageLoad = async ({ fetch, url }) => {
	const p = url.searchParams;
	const today = new Date().toLocaleDateString('sv');
	const from = p.get('dal') ?? today;
	const plusWeek = new Date(new Date(`${from}T12:00:00`).getTime() + 6 * 86_400_000);
	const to = p.get('al') ?? plusWeek.toLocaleDateString('sv');
	const start = new Date(`${from}T00:00:00`);
	const end = new Date(new Date(`${to}T00:00:00`).getTime() + 86_400_000);
	const query = new URLSearchParams({ from: start.toISOString(), to: end.toISOString() });
	for (const [k, name] of [
		['spazio', 'space_id'],
		['tipo', 'kind'],
		['tag', 'tag'],
		['cerca', 'q']
	])
		if (p.get(k)) query.set(name, p.get(k)!);
	const status = p.get('stato');
	if (status) query.set('status', status === 'tutti' ? 'all' : status);
	if (p.get('pagata')) query.set('paid', String(p.get('pagata') === '1'));
	if (p.get('entrata')) query.set('checked_in', String(p.get('entrata') === '1'));
	const sort = p.get('ordine') ?? '';
	const key = SORTS[sort.replace(/^-/, '')];
	if (key) query.set('sort', `${sort.startsWith('-') ? '-' : ''}${key}`);
	const [spaces, bookings] = await Promise.all([
		api<Schemas['BookableSpace'][]>('/bookable-spaces', { fetch }),
		api<Schemas['BookingPage']>(`/bookings/paged?${query}${pageParams(url)}`, { fetch })
	]);
	return { spaces, bookings, from, to };
};
