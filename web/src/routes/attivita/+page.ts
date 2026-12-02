import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Attività aperte alle iscrizioni online: pagina pubblica, senza accesso. */
export const load: PageLoad = async ({ fetch }) => ({
	offers: await api<Schemas['PortalOffer'][]>('/public/offers', { fetch })
});
