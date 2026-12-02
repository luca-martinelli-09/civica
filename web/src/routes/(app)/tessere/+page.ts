import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const bodies = await api<Schemas['AffiliationBody'][]>('/affiliation-bodies', { fetch });
	const body = url.searchParams.get('ente') ?? bodies[0]?.id ?? '';
	const cards = body
		? await api<Schemas['Card'][]>(`/cards?affiliation_body_id=${body}`, { fetch })
		: [];
	return { bodies, body, cards };
};
