import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

// `nuovo` crea un'entità, altrimenti si modifica quella con l'id
export const load: PageLoad = async ({ fetch, params }) => {
	const structure = await api<Schemas['Structure']>('/structure', { fetch });
	const entity =
		params.id === 'nuovo' ? null : structure.legal_entities.find((e) => e.id === params.id);
	if (entity === undefined) error(404);
	return { entity, legalForms: structure.legal_forms };
};
