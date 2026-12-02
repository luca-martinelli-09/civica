import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	offers: await api<Schemas['PortalOffer'][]>('/portal/offers', { fetch })
});
