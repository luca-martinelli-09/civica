import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [
		structure,
		relationshipTypes,
		relationTypes,
		documentTypes,
		branding,
		offerTypes,
		inherited,
		taxRules,
		spaces,
		language,
		lists
	] = await Promise.all([
		api<Schemas['Structure']>('/structure', { fetch }),
		api<Schemas['RelationshipType'][]>('/relationship-types', { fetch }),
		api<Schemas['RelationType'][]>('/relation-types', { fetch }),
		api<Schemas['DocumentType'][]>('/document-types', { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch }),
		api<Schemas['OfferType'][]>('/offer-types', { fetch }),
		api<Schemas['InheritedStates']>('/offer-types/inherited', { fetch }),
		api<Schemas['TaxRule'][]>('/tax-rules', { fetch }),
		api<Schemas['Space'][]>('/spaces', { fetch }),
		api<Schemas['TenantLanguage']>('/tenant/language', { fetch }),
		api<Schemas['OptionList'][]>('/option-lists', { fetch })
	]);
	return {
		structure,
		relationshipTypes,
		relationTypes,
		documentTypes,
		branding,
		offerTypes,
		inherited,
		taxRules,
		spaces,
		language,
		channels: lists.find((l) => l.code === 'contact_channels') ?? null
	};
};
