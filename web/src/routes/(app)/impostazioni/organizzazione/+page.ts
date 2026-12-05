import { api, ApiError, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, parent }) => {
	const { me } = await parent();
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
		lists,
		taskStatuses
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
		api<Schemas['OptionList'][]>('/option-lists', { fetch }),
		// senza il permesso (o con il modulo spento) la scheda degli stati non c'è
		me.hidden_modules.includes('projects')
			? Promise.resolve(null)
			: api<Schemas['Status'][]>('/task-statuses', { fetch }).catch((e) => {
					if (e instanceof ApiError && e.status === 403) return null;
					throw e;
				})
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
		channels: lists.find((l) => l.code === 'contact_channels') ?? null,
		taskStatuses
	};
};
