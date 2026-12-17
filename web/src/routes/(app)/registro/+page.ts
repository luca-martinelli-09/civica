import { api, type Schemas } from '#lib/api.js';
import { allPages, emptyParams, pageParams } from '#lib/filters.js';
import { asView, day, range } from '#lib/calendar.js';
import type { PageLoad } from './$types';

/**
 * Le lezioni del periodo, coi filtri dall'API. L'elenco è a pagine; mese, settimana e giorno
 * sono calendari e prendono tutte le lezioni del periodo.
 */
export const load: PageLoad = async ({ fetch, url }) => {
	const p = url.searchParams;
	const view = asView(p.get('vista'));
	// `settimana` è il nome di prima, quando il registro mostrava solo la settimana
	const anchor = day(p.get('giorno') ?? p.get('settimana'));
	const { from, to } = range(view, anchor);
	const mine = p.get('mie') === '1';
	const query = new URLSearchParams({
		from: from.toISOString(),
		to: to.toISOString(),
		mine: String(mine)
	});
	if (p.get('corso')) query.set('offer_id', p.get('corso')!);
	if (p.get('insegnante')) query.set('staff_person_id', p.get('insegnante')!);
	if (p.get('registrata')) query.set('recorded', String(p.get('registrata') === '1'));
	const path = `/occurrences/paged?${emptyParams(query)}`;
	const first = await api<Schemas['OccurrencePage']>(
		view === 'elenco' ? `${path}${pageParams(url)}` : `${path}&per_page=200`,
		{ fetch }
	);
	// un calendario con più di 200 lezioni le prende tutte
	const occurrences =
		view !== 'elenco' && first.total > first.items.length
			? { ...first, items: await allPages<Schemas['OccurrenceRow']>(path, { fetch }) }
			: first;
	return { occurrences, view, anchor, from, to, mine };
};
