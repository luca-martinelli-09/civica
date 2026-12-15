import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Il rendiconto di una raccolta fondi (`?entita=`: predefinita la prima). */
export const load: PageLoad = async ({ fetch, url, params }) => {
	const entity =
		url.searchParams.get('entita') ||
		(await api<Schemas['Branding'][]>('/branding', { fetch }))[0]?.legal_entity_id;
	if (!entity) error(404);
	const path = `/legal-entities/${entity}/fundraising-statements/${params.id}`;
	return { path, statement: await api<Schemas['FundraisingStatement']>(path, { fetch }) };
};
