import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** I dati della persona scelta (`?persona=`), di serie chi accede, con i campi personalizzati. */
export const load: PageLoad = async ({ fetch, parent, url }) => {
	const { family } = await parent();
	const asked = url.searchParams.get('persona');
	const who = family.find((p) => p.id === asked) ?? family.find((p) => p.relation === 'self');
	if (!who) return { profile: null, custom: null };
	const [profile, custom] = await Promise.all([
		api<Schemas['PortalProfile']>(`/portal/people/${who.id}/profile`, { fetch }),
		api<Schemas['PortalCustom']>(`/portal/people/${who.id}/custom`, { fetch })
	]);
	return { profile, custom };
};
