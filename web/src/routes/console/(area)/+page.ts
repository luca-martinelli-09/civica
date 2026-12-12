import { api, type Schemas } from '#lib/api.js';
import { pageParams, sortParam } from '#lib/filters.js';
import { statusFromParam } from './tenant-status.js';
import type { PageLoad } from './$types';

/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = { nome: 'name', creato: 'created_at' };

/** Gli enti: ricerca (`?cerca=`), stato (`?stato=`), ordine e pagine dall'API. */
export const load: PageLoad = async ({ fetch, url }) => {
	const p = url.searchParams;
	const query = new URLSearchParams();
	if (p.get('cerca')) query.set('q', p.get('cerca')!);
	const status = statusFromParam(p.get('stato'));
	if (status) query.set('status', status);
	const sort = sortParam(p, SORTS);
	if (sort) query.set('sort', sort);
	const tenants = await api<Schemas['Page_PlatformTenant']>(
		`/platform/tenants?${query}${pageParams(url)}`,
		{ fetch }
	);
	return { tenants };
};
