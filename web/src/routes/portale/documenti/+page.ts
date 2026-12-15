import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** I documenti a scadenza di ogni persona della famiglia (certificati e simili). */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { family } = await parent();
	const docs = await Promise.all(
		family.map((p) =>
			api<Schemas['PortalDocuments']>(`/portal/people/${p.id}/documents`, { fetch }).then((d) => ({
				person: p,
				documents: d.documents.filter((doc) => !doc.portal_hidden)
			}))
		)
	);
	return { docs, wide: true };
};
