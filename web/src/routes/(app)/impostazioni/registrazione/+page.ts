import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	signup: await api<Schemas['FamilySignupSettings']>('/tenant/family-signup', { fetch })
});
