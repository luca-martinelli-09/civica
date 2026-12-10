import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [categories, options, structure, lists, fieldGroups] = await Promise.all([
		api<Schemas['AssetCategory'][]>('/asset-categories', { fetch }),
		api<Schemas['AssetOptions']>('/asset-options', { fetch }),
		api<Schemas['Structure']>('/structure', { fetch }),
		api<Schemas['OptionList'][]>('/option-lists', { fetch }),
		api<Schemas['FieldGroup'][]>('/custom-fields?entity=asset', { fetch })
	]);
	return { categories, options, structure, lists, fieldGroups };
};
