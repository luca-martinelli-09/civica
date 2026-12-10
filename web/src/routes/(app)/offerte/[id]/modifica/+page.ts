import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [detail, types, units, seasons] = await Promise.all([
		api<Schemas['OfferDetail']>(`/offers/${params.id}`, { fetch }),
		api<Schemas['OfferType'][]>('/offer-types', { fetch }),
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['Season'][]>('/seasons', { fetch })
	]);
	return { offer: detail.offer, types, units, seasons };
};
