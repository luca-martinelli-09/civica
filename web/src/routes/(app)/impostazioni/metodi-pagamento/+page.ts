import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({
	entities: await api<Schemas['EntityPaymentMethods'][]>('/payment-methods', { fetch })
});
