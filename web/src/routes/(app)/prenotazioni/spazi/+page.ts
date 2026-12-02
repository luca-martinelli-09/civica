import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Spazi ed eventi con lo stato di prenotazione, e le sezioni per crearne di nuovi. */
export const load: PageLoad = async ({ fetch }) => {
	const [spaces, structure] = await Promise.all([
		api<Schemas['Space'][]>('/spaces', { fetch }),
		api<Schemas['Structure']>('/structure', { fetch })
	]);
	return { spaces, structure };
};
