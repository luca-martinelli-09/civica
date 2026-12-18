import { api, unlessForbidden, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [lists, groups, relationshipGroups, membershipGroups, assetGroups, categories, roles] =
		await Promise.all([
			api<Schemas['OptionList'][]>('/option-lists', { fetch }),
			api<Schemas['FieldGroup'][]>('/custom-fields?entity=party', { fetch }),
			api<Schemas['FieldGroup'][]>('/custom-fields?entity=relationship', { fetch }),
			api<Schemas['FieldGroup'][]>('/custom-fields?entity=membership', { fetch }),
			api<Schemas['FieldGroup'][]>('/custom-fields?entity=asset', { fetch }),
			api<Schemas['AssetCategory'][]>('/asset-categories', { fetch }),
			// chi non gestisce i ruoli non li sceglie nei campi
			api<Schemas['Roles']>('/roles', { fetch }).catch(unlessForbidden(null))
		]);
	return {
		lists,
		groups,
		relationshipGroups,
		membershipGroups,
		assetGroups,
		categories,
		roles: roles?.roles ?? []
	};
};
