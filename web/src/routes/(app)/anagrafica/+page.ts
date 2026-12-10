import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Il filtro del tipo nell'indirizzo (`?tipo=`) e il suo valore nell'API. */
const KINDS = { persone: 'person', organizzazioni: 'organization' } as const;

export const load: PageLoad = async ({ fetch, url }) => {
	const query = new URLSearchParams();
	for (const key of ['q', 'page']) {
		const value = url.searchParams.get(key);
		if (value) query.set(key, value);
	}
	const tipo = url.searchParams.get('tipo');
	const kind = tipo && tipo in KINDS ? KINDS[tipo as keyof typeof KINDS] : null;
	if (kind) query.set('kind', kind);
	return {
		kind,
		parties: await api<Schemas['Page_PartyRow']>(`/parties?${query}`, { fetch })
	};
};
