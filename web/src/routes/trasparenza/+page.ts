import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Pagina trasparenza: pubblica, senza accesso. Predefinito l'anno scorso. */
export const load: PageLoad = async ({ fetch, url }) => {
	const year = url.searchParams.get('anno');
	const page = await api<Schemas['Transparency']>(
		`/public/transparency${year ? `?year=${encodeURIComponent(year)}` : ''}`,
		{ fetch }
	);
	return { page };
};
