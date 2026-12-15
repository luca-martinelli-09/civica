import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/**
 * Anagrafica, contatti principali, indirizzo e campi personalizzati della persona scelta
 * (`?persona=`), di serie chi accede.
 */
export const load: PageLoad = async ({ fetch, parent, url }) => {
	const { family } = await parent();
	const asked = url.searchParams.get('persona');
	const who = family.find((p) => p.id === asked) ?? family.find((p) => p.relation === 'self');
	if (!who) error(404);
	const [profile, custom] = await Promise.all([
		api<Schemas['PortalProfile']>(`/portal/people/${who.id}/profile`, { fetch }),
		api<Schemas['PortalCustom']>(`/portal/people/${who.id}/custom`, { fetch })
	]);
	if (!profile.editable) error(403);
	return { profile, custom };
};
