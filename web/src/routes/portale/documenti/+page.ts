import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/**
 * I documenti di ogni persona della famiglia: quelli emessi dalla segreteria (attestati e
 * simili) e quelli a scadenza registrati dalla famiglia (certificati).
 */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { family } = await parent();
	const docs = await Promise.all(
		family.map(async (p) => {
			const [documents, issued] = await Promise.all([
				api<Schemas['PortalDocuments']>(`/portal/people/${p.id}/documents`, { fetch }),
				api<Schemas['IssuedDocument'][]>(`/portal/people/${p.id}/issued-documents`, { fetch })
			]);
			return { person: p, documents, issued };
		})
	);
	return { docs };
};
