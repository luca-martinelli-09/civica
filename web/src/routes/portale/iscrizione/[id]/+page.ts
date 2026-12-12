import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** L'offerta (dall'elenco di quelle aperte) e le sue informative. */
export const load: PageLoad = async ({ fetch, params }) => {
	const offers = await api<Schemas['PortalOffer'][]>('/portal/offers', { fetch });
	const offer = offers.find((o) => o.id === params.id);
	if (!offer) error(404);
	const notices = await api<Schemas['OfferNotice'][]>(`/portal/offers/${offer.id}/notices`, {
		fetch
	});
	return { offer, notices };
};
