import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Pagina del provider di pagamento finto (solo sviluppo): imita il checkout di un provider vero. */
export const load: PageLoad = async ({ fetch, params }) => ({
	reference: params.ref,
	checkout: await api<Schemas['FakeCheckout']>(
		`/public/fake-checkout/${encodeURIComponent(params.ref)}`,
		{ fetch }
	)
});
