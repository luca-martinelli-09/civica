import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Le tessere a cui fare domanda e, per chi si può iscrivere, se è già socio o ha una domanda. */
export const load: PageLoad = async ({ fetch }) => ({
	applications: await api<Schemas['PortalMembershipApplications']>(
		'/portal/membership-applications',
		{ fetch }
	)
});
