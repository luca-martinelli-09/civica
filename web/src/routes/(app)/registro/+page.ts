import { api, type Schemas } from '#lib/api.js';
import { asView, day, range } from './calendar.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const view = asView(url.searchParams.get('vista'));
	// `settimana` è il nome di prima, quando il registro mostrava solo la settimana
	const anchor = day(url.searchParams.get('giorno') ?? url.searchParams.get('settimana'));
	const { from, to } = range(view, anchor);
	const mine = url.searchParams.get('mie') === '1';
	const query = new URLSearchParams({
		from: from.toISOString(),
		to: to.toISOString(),
		mine: String(mine)
	});
	const occurrences = await api<Schemas['OccurrenceRow'][]>(`/occurrences?${query}`, { fetch });
	return { occurrences, view, anchor, from, to, mine };
};
