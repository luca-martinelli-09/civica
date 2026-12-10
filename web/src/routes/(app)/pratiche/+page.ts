import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	practices: await api<Schemas['Practice'][]>('/practices', { fetch })
});
