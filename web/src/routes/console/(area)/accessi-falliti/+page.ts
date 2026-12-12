import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Gli accessi falliti delle ultime 24 ore, per indirizzo e per ente. */
export const load: PageLoad = async ({ fetch }) => ({
	failures: await api<Schemas['LoginFailures']>('/platform/login-failures?hours=24', { fetch })
});
