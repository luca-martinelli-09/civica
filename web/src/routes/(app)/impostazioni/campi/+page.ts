import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [lists, groups, organizationGroups, relationshipGroups, assetGroups, categories, roles] =
		await Promise.all([
			api<Schemas['OptionList'][]>('/option-lists', { fetch }),
			api<Schemas['FieldGroup'][]>('/custom-fields', { fetch }),
			api<Schemas['FieldGroup'][]>('/custom-fields?entity=organization', { fetch }),
			api<Schemas['FieldGroup'][]>('/custom-fields?entity=relationship', { fetch }),
			api<Schemas['FieldGroup'][]>('/custom-fields?entity=asset', { fetch }),
			api<Schemas['AssetCategory'][]>('/asset-categories', { fetch }),
			api<Schemas['Roles']>('/roles', { fetch })
		]);
	return {
		lists,
		groups,
		organizationGroups,
		relationshipGroups,
		assetGroups,
		categories,
		roles: roles.roles
	};
};
