import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const get = <T>(path: string) => api<T>(`/persons/${params.id}${path}`, { fetch });
	const [
		person,
		family,
		access,
		timeline,
		merges,
		relationships,
		relations,
		custom,
		groups,
		relationshipFields,
		lists,
		documents,
		issued,
		checks,
		standingGroups,
		cards,
		consents,
		charges,
		payments,
		credit,
		points
	] = await Promise.all([
		get<Schemas['Person']>(''),
		get<Schemas['Family']>('/family'),
		get<Schemas['Access']>('/access'),
		get<Schemas['TimelineItem'][]>('/timeline'),
		get<Schemas['MergeInfo'][]>('/merges'),
		get<Schemas['PersonRelationship'][]>('/relationships'),
		get<Schemas['PersonRelation'][]>('/relations'),
		get<Schemas['CustomValues']>('/custom'),
		api<Schemas['FieldGroup'][]>('/custom-fields', { fetch }),
		api<Schemas['FieldGroup'][]>('/custom-fields?entity=relationship', { fetch }),
		api<Schemas['OptionList'][]>('/option-lists', { fetch }),
		get<Schemas['PersonDocument'][]>('/documents'),
		get<Schemas['IssuedDocument'][]>('/issued-documents'),
		get<Schemas['Finding'][]>('/checks'),
		get<Schemas['GroupMember'][]>('/standing-groups'),
		get<Schemas['Card'][]>('/cards'),
		get<Schemas['PersonConsent'][]>('/consents'),
		get<Schemas['Charge'][]>('/charges'),
		get<Schemas['PersonPayment'][]>('/payments'),
		get<Schemas['Credit'][]>('/credit'),
		get<Schemas['ContactPoint'][]>('/contact-points')
	]);
	return {
		person,
		family,
		access,
		timeline,
		merges,
		relationships,
		relations,
		custom,
		groups,
		relationshipFields,
		lists,
		documents,
		issued,
		checks,
		standingGroups,
		cards,
		consents,
		charges,
		payments,
		credit,
		points
	};
};
