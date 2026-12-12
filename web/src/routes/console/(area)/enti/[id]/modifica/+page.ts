import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** La scheda di un ente nella console. */
export const load: PageLoad = async ({ fetch, params }) => ({
	tenant: await api<Schemas['TenantDetail']>(`/platform/tenants/${params.id}`, { fetch })
});
