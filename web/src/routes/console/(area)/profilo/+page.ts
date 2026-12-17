import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Il profilo dell'operatore che ha aperto la console. */
export const load: PageLoad = async ({ fetch }) => ({
	profile: await api<Schemas['OperatorProfile']>('/platform/profile', { fetch }),
	passkeys: await api<Schemas['PasskeyInfo'][]>('/platform/passkeys', { fetch })
});
