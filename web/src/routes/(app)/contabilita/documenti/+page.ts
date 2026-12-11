import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Fatture (emesse e in bozza) e preventivi dell'ente, con le entità che li emettono. */
export const load: PageLoad = async ({ fetch }) => {
	const [invoices, drafts, estimates, branding] = await Promise.all([
		api<Schemas['InvoiceSummary'][]>('/invoices', { fetch }),
		api<Schemas['InvoiceDraft'][]>('/invoice-drafts', { fetch }),
		api<Schemas['Estimate'][]>('/estimates', { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch })
	]);
	return {
		invoices,
		drafts,
		estimates,
		entities: branding.map((e) => ({ id: e.legal_entity_id, name: e.name }))
	};
};
