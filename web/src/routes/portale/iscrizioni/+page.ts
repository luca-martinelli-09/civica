import { api, type Schemas } from '#lib/api.js';
import { details } from '../rate.js';
import type { PageLoad } from './$types';

/** Le iscrizioni di ogni persona della famiglia, con rate e incassi, e le attività aperte. */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { family } = await parent();
	const [people, offers] = await Promise.all([
		details(family, fetch),
		api<Schemas['PortalOffer'][]>('/portal/offers', { fetch })
	]);
	return { people, offers, wide: true };
};
