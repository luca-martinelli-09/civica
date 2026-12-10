import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Una regola di prezzo, oppure una nuova (`nuovo`), con i campi delle condizioni. */
export const load: PageLoad = async ({ fetch, params }) => {
	const [rules, catalog] = await Promise.all([
		api<Schemas['PriceRule'][]>('/price-rules', { fetch }),
		api<Schemas['CatalogField'][]>('/price-rules/catalog', { fetch })
	]);
	const rule = params.code === 'nuovo' ? null : rules.find((r) => r.code === params.code);
	if (rule === undefined) error(404);
	return { rule, catalog };
};
