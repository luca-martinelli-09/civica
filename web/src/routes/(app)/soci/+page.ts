import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import { memberQuery, memberSort } from './members.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	// le entità vengono dall'identità visiva: basta il permesso di lettura delle persone
	const branding = api<Schemas['Branding'][]>('/branding', { fetch });
	const [members, types, entities, applications, toRatify, lapsing, comingOfAge, bodies, rules] =
		await Promise.all([
			api<Schemas['Page_Member']>(
				`/members?${memberQuery(url)}${memberSort(url)}${pageParams(url)}`,
				{ fetch }
			),
			api<Schemas['MembershipType'][]>('/membership-types', { fetch }),
			branding,
			api<Schemas['Application'][]>('/membership-applications', { fetch }),
			api<Schemas['Member'][]>('/memberships/to-ratify', { fetch }),
			api<Schemas['Member'][]>('/memberships/lapsing', { fetch }),
			api<Schemas['ComingOfAge'][]>('/memberships/coming-of-age', { fetch }),
			api<Schemas['AffiliationBody'][]>('/affiliation-bodies', { fetch }),
			// gli stati del filtro: quelli delle regole di ogni entità
			branding.then((list) =>
				Promise.all(
					list.map((e) =>
						api<Schemas['StatusRule'][]>(
							`/membership-status-rules?legal_entity_id=${e.legal_entity_id}`,
							{ fetch }
						)
					)
				)
			)
		]);
	return {
		members,
		types,
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name })),
		statuses: [...new Map(rules.flat().map((r) => [r.code, r.label])).entries()].map(
			([value, label]) => ({ value, label })
		),
		// gli stati manuali che non chiudono il rapporto: lo stato in massa
		manual: [
			...new Map(
				rules
					.flat()
					.filter((r) => r.is_manual && !r.ends_membership)
					.map((r) => [r.code, r.label])
			).entries()
		].map(([value, label]) => ({ value, label })),
		// gli stati manuali che chiudono il rapporto: la decadenza in blocco dei morosi
		ending: [
			...new Map(
				rules
					.flat()
					.filter((r) => r.is_manual && r.ends_membership)
					.map((r) => [
						r.code,
						{ value: r.code, label: r.label, lapse: r.end_reason_code === 'lapse' }
					])
			).values()
		],
		applications,
		toRatify,
		lapsing,
		comingOfAge,
		bodies
	};
};
