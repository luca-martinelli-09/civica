import { api, ApiError, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import { m } from '#lib/paraglide/messages.js';
import type { PageLoad } from './$types';
import { LIST_KEYS, type ListKey } from './keys.js';

/** L'elenco scelto (`?elenco=`) con i suoi filtri, l'anteprima e i modelli salvati. */
export const load: PageLoad = async ({ fetch, url }) => {
	const optional = <T>(path: string, fallback: T) => api<T>(path, { fetch }).catch(() => fallback);
	const [lists, exports, structure] = await Promise.all([
		api<Schemas['ListInfo'][]>('/lists', { fetch }),
		optional<Schemas['Exports'] | null>(`/exports?${pageParams(url).slice(1)}`, null),
		api<Schemas['Structure']>('/structure', { fetch })
	]);
	const code = url.searchParams.get('elenco') ?? lists[0]?.code ?? '';
	const list = lists.find((l) => l.code === code) ?? null;
	const params: Partial<Record<ListKey, string>> = {};
	for (const key of LIST_KEYS) {
		const value = url.searchParams.get(key);
		// gli interruttori della barra dei filtri scrivono 1, l'API vuole true
		if (value) params[key] = value === '1' && key === 'volunteer_engagements' ? 'true' : value;
	}
	const page = url.searchParams.get('pagina') ?? '1';
	const needs = (filter: string) => list?.filters.includes(filter) ?? false;
	const [spaces, bodies, accounts, tags, centers, relationshipTypes, preview] = await Promise.all([
		needs('space') ? optional<Schemas['Space'][]>('/spaces', []) : [],
		needs('affiliation_body')
			? optional<Schemas['AffiliationBody'][]>('/affiliation-bodies', [])
			: [],
		needs('cash_account') ? optional<Schemas['BankAccount'][]>('/bank/accounts', []) : [],
		needs('tag') ? optional<Schemas['Tag'][]>('/tags', []) : [],
		needs('cost_center') ? optional<Schemas['CostCenter'][]>('/cost-centers', []) : [],
		needs('relationship_type')
			? optional<Schemas['RelationshipType'][]>('/relationship-types', [])
			: [],
		list && !url.searchParams.get('vista')
			? api<Schemas['ListPreview']>(
					`/lists/${code}/preview?${new URLSearchParams({ ...params, page, per_page: '25' })}`,
					{
						fetch
					}
				)
					.then((p) => ({ table: p, error: null }))
					.catch((e) => ({
						table: null,
						error: e instanceof ApiError ? e.message : m.error_internal()
					}))
			: { table: null, error: null }
	]);
	return {
		lists,
		list,
		params,
		preview,
		exports,
		structure,
		options: { spaces, bodies, accounts, tags, centers, relationshipTypes },
		template: url.searchParams.get('modello') ?? '',
		view: url.searchParams.get('vista') ?? ''
	};
};
