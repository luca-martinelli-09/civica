import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** La registrazione delle famiglie, o con `?modulo=domanda` la domanda di ammissione dal portale. */
export const load: PageLoad = async ({ fetch, url }) => {
	const application = url.searchParams.get('modulo') === 'domanda';
	const path = application ? '/tenant/membership-application-flow' : '/tenant/family-signup';
	return {
		application,
		signup: await api<Schemas['FamilySignupSettings']>(path, { fetch })
	};
};
