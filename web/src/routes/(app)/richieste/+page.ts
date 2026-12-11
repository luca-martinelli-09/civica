import { api, type Schemas } from '#lib/api.js';
import { pageParams, sortParam } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = { persona: 'person', data: 'date', stato: 'status' };
const KINDS: Record<string, string> = {
	attendance: 'attendance_certificate',
	tax_summary: 'tax_summary'
};

export const load: PageLoad = async ({ fetch, url }) => {
	const get = (k: string) => url.searchParams.get(k) ?? '';
	const q = new URLSearchParams();
	if (KINDS[get('documento')]) q.set('kind', KINDS[get('documento')]);
	for (const [k, api] of [
		['stato', 'status'],
		['cerca', 'q'],
		['dal', 'from'],
		['al', 'to']
	])
		if (get(k)) q.set(api, get(k));
	const sort = sortParam(url.searchParams, SORTS);
	if (sort) q.set('sort', sort);
	return {
		requests: await api<Schemas['Page_DocumentRequest']>(
			`/document-requests?${q}${pageParams(url)}`,
			{ fetch }
		)
	};
};
