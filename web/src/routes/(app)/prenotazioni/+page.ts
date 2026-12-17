import { today as todayIso } from '#lib/format.js';
import { api, type Schemas } from '#lib/api.js';
import { day, iso, range, type View } from '#lib/calendar.js';
import { calView, type CalView } from '#lib/booking-calendar.js';
import { allPages, emptyParams, pageParams, sortParam } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	quando: 'when',
	spazio: 'space',
	persona: 'person',
	stato: 'status'
};

/**
 * Il calendario: tutte le prenotazioni del giorno, della settimana o del mese (anche oltre una
 * pagina), con spazio, tipologia e stato dall'API, e le fasce d'apertura degli spazi.
 */
async function calendar(fetch: typeof globalThis.fetch, p: URLSearchParams, view: CalView) {
	const anchor = day(p.get('giorno'));
	const span = range(view as View, anchor);
	const last = new Date(span.to.getFullYear(), span.to.getMonth(), span.to.getDate() - 1);
	const query = new URLSearchParams({ from: span.from.toISOString(), to: span.to.toISOString() });
	const hours = new URLSearchParams({ from: iso(span.from), to: iso(last) });
	if (p.get('spazio')) {
		query.set('space_id', p.get('spazio')!);
		hours.set('space_id', p.get('spazio')!);
	}
	if (p.get('tipo')) query.set('kind', p.get('tipo')!);
	const status = p.get('stato');
	if (status) query.set('status', status === 'tutti' ? 'all' : status);
	const path = `/bookings/paged?${query}`;
	const [spaces, first, open] = await Promise.all([
		api<Schemas['BookableSpace'][]>('/bookable-spaces', { fetch }),
		api<Schemas['BookingPage']>(`${path}&per_page=200`, { fetch }),
		api<Schemas['OpenHours'][]>(`/bookable-spaces/hours?${hours}`, { fetch })
	]);
	// un calendario con più di 200 prenotazioni le prende tutte
	const bookings =
		first.total > first.items.length
			? { ...first, items: await allPages<Schemas['Booking']>(path, { fetch }) }
			: first;
	return { spaces, bookings, from: iso(span.from), to: iso(last), view, anchor, span, hours: open };
}

/**
 * Le prenotazioni del periodo scelto (da oggi per una settimana), a pagine, con filtri e ordine
 * dall'API; senza il filtro dello stato le annullate e rifiutate restano fuori.
 */
export const load: PageLoad = async ({ fetch, url }) => {
	const p = url.searchParams;
	const view = calView(p.get('vista'));
	if (view) return calendar(fetch, p, view);
	const today = todayIso();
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
	const sort = sortParam(p, SORTS);
	if (sort) query.set('sort', sort);
	const [spaces, bookings] = await Promise.all([
		api<Schemas['BookableSpace'][]>('/bookable-spaces', { fetch }),
		api<Schemas['BookingPage']>(`/bookings/paged?${emptyParams(query)}${pageParams(url)}`, {
			fetch
		})
	]);
	return { spaces, bookings, from, to, view, anchor: null, span: null, hours: [] };
};
