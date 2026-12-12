import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Gli operatori della piattaforma. */
export const load: PageLoad = async ({ fetch }) => ({
	operators: await api<Schemas['PlatformOperator'][]>('/platform/operators', { fetch })
});
