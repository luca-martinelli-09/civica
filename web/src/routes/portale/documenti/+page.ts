import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/**
 * I documenti di ogni persona della famiglia: quelli emessi dalla segreteria (attestati e
 * simili) e quelli a scadenza registrati dalla famiglia (certificati).
 */
export const load: PageLoad = async ({ fetch, parent }) => {
	const [{ family }, { people, types }] = await Promise.all([
		parent(),
		api<Schemas['FamilyDocuments']>('/portal/documents', { fetch })
	]);
	return {
		docs: people.flatMap((d) => {
			const person = family.find((p) => p.id === d.person_id);
			return person
				? [{ person, documents: { documents: d.documents, types }, issued: d.issued }]
				: [];
		})
	};
};
