import { redirect } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/**
 * La revisione di una persona alla volta, la prima dell'elenco del layout; con i dati da
 * modificare solo se la segreteria ha chiesto di controllarli. Niente da rivedere: al portale.
 */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { review } = await parent();
	const current = review[0];
	if (!current) redirect(307, '/portale');
	const id = current.person.id;
	const edit = current.editable && current.requests.length > 0;
	const [profile, custom] = edit
		? await Promise.all([
				api<Schemas['PortalProfile']>(`/portal/people/${id}/profile`, { fetch }),
				api<Schemas['PortalCustom']>(`/portal/people/${id}/custom`, { fetch })
			])
		: [null, null];
	return { current, total: review.length, profile, custom };
};
