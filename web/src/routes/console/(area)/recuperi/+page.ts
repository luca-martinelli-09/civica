import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** I recuperi dell'accesso aperti dagli operatori. */
export const load: PageLoad = async ({ fetch }) => ({
	recoveries: await api<Schemas['AccessRecovery'][]>('/platform/recoveries', { fetch })
});
