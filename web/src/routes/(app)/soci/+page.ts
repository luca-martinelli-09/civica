import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	// i rapporti cessati si caricano solo se il filtro «Rapporto» li chiede
	const ended = ['cessati', 'tutti'].includes(url.searchParams.get('rapporto') ?? '');
	// le entità vengono dall'identità visiva: basta il permesso di lettura delle persone
	const [members, types, entities, applications, toRatify, lapsing, comingOfAge, bodies] =
		await Promise.all([
			api<Schemas['Member'][]>(`/memberships?include_ended=${ended}`, { fetch }),
			api<Schemas['MembershipType'][]>('/membership-types', { fetch }),
			api<Schemas['Branding'][]>('/branding', { fetch }),
			api<Schemas['Application'][]>('/membership-applications', { fetch }),
			api<Schemas['Member'][]>('/memberships/to-ratify', { fetch }),
			api<Schemas['Member'][]>('/memberships/lapsing', { fetch }),
			api<Schemas['ComingOfAge'][]>('/memberships/coming-of-age', { fetch }),
			api<Schemas['AffiliationBody'][]>('/affiliation-bodies', { fetch })
		]);
	return {
		members,
		types,
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name })),
		ended,
		applications,
		toRatify,
		lapsing,
		comingOfAge,
		bodies
	};
};
