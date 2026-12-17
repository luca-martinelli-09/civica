import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Gli incassi di un periodo (predefinito l'anno in corso); gli altri filtri li applica la pagina. */
export const load: PageLoad = async ({ fetch, url }) => {
	const year = new Date().getFullYear();
	const query = new URLSearchParams({
		from: url.searchParams.get('dal') || `${year}-01-01`,
		to: url.searchParams.get('al') || `${year}-12-31`
	});
	return { payments: await api<Schemas['PersonPayment'][]>(`/payments?${query}`, { fetch }) };
};
