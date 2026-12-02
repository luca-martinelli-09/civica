import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Spazi prenotabili senza accesso: pagina pubblica; `?spazio=<codice>` solo quello (anche se è
 * nascosto: il link diretto). */
export const load: PageLoad = async ({ fetch, url }) => {
	const only = url.searchParams.get('spazio');
	const query = only ? `?${new URLSearchParams({ space: only })}` : '';
	return {
		spaces: await api<Schemas['BookableSpace'][]>(`/public/bookable-spaces${query}`, { fetch })
	};
};
