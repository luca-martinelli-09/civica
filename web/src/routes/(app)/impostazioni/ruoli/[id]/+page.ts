import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Un ruolo con chi lo ha, oppure un ruolo nuovo (`nuovo`); il catalogo dei permessi in ogni caso. */
export const load: PageLoad = async ({ fetch, params }) => {
	const [roles, detail] = await Promise.all([
		api<Schemas['Roles']>('/roles', { fetch }),
		params.id === 'nuovo'
			? Promise.resolve(null)
			: api<Schemas['RoleDetail']>(`/roles/${params.id}`, { fetch })
	]);
	return { roles, detail };
};
