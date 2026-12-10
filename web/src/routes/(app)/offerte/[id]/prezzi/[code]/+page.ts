import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Una voce del listino dell'offerta (`nuova` per aggiungerne una), con le scelte del modulo. */
export const load: PageLoad = async ({ fetch, params }) => {
	const [detail, prices, natures, categories, plans, units, membershipTypes] = await Promise.all([
		api<Schemas['OfferDetail']>(`/offers/${params.id}`, { fetch }),
		api<Schemas['OfferPrice'][]>(`/offers/${params.id}/prices`, { fetch }),
		api<Schemas['RevenueNature'][]>('/revenue-natures', { fetch }),
		api<Schemas['RevenueCategory'][]>('/revenue-categories', { fetch }),
		api<Schemas['InstallmentPlan'][]>('/installment-plans', { fetch }),
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['MembershipType'][]>('/membership-types', { fetch })
	]);
	// shortcut: una voce col codice «nuova» si apre come nuova; basta finché i codici vengono dai nomi
	const index = params.code === 'nuova' ? null : prices.findIndex((p) => p.code === params.code);
	if (index === -1) error(404);
	return {
		offer: detail.offer,
		prices,
		index,
		natures,
		categories,
		plans,
		units,
		membershipTypes: membershipTypes.filter((t) => t.active)
	};
};
