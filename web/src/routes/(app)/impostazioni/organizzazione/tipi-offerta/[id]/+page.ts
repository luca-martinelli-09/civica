import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

// `nuovo` crea un tipo, altrimenti si modifica quello con l'id
export const load: PageLoad = async ({ fetch, params }) => {
	const [types, inherited, taxRules] = await Promise.all([
		api<Schemas['OfferType'][]>('/offer-types', { fetch }),
		api<Schemas['InheritedStates']>('/offer-types/inherited', { fetch }),
		api<Schemas['TaxRule'][]>('/tax-rules', { fetch })
	]);
	const type = params.id === 'nuovo' ? null : types.find((t) => t.id === params.id);
	if (type === undefined) error(404);
	return { type, inherited, taxRules };
};
