import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Il catalogo: le attività aperte alle iscrizioni e gli spazi o eventi da prenotare. */
export const load: PageLoad = async ({ fetch }) => {
	const [offers, spaces] = await Promise.all([
		api<Schemas['PortalOffer'][]>('/portal/offers', { fetch }),
		api<Schemas['BookableSpace'][]>('/bookable-spaces', { fetch })
	]);
	return { offers, spaces, wide: true };
};
