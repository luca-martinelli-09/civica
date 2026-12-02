import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Widget delle attività per i siti autorizzati (frame-ancestors in hooks.server.ts). */
export const load: PageLoad = async ({ fetch }) => ({
	offers: await api<Schemas['PortalOffer'][]>('/public/offers', { fetch })
});
