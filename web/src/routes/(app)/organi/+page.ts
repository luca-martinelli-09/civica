import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [bodies, catalog, structure, warnings, roles] = await Promise.all([
		api<Schemas['Body'][]>('/bodies', { fetch }),
		api<Schemas['GovernanceCatalog']>('/governance/catalog', { fetch }),
		api<Schemas['Structure']>('/structure', { fetch }),
		api<Schemas['GovernanceWarnings']>('/governance/warnings', { fetch }),
		api<Schemas['Roles']>('/roles', { fetch }).catch(() => null)
	]);
	return { bodies, catalog, structure, warnings, roles: roles?.roles ?? [] };
};
