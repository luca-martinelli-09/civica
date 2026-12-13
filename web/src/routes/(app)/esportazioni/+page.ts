import { toCents } from '#lib/revenue.js';
import { api, ApiError, type Schemas, unlessForbidden } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import { m } from '#lib/paraglide/messages.js';
import type { PageLoad } from './$types';
import { BOOL_KEYS, CENTS_KEYS, LIST_KEYS, type ListKey } from './keys.js';

/** L'elenco scelto (`?elenco=`) con i suoi filtri, l'anteprima e i modelli salvati. */
export const load: PageLoad = async ({ fetch, url }) => {
	const optional = <T>(path: string, fallback: T) =>
		api<T>(path, { fetch }).catch(unlessForbidden(fallback));
	const [lists, exports, structure] = await Promise.all([
		api<Schemas['ListInfo'][]>('/lists', { fetch }),
		optional<Schemas['Exports'] | null>(`/exports?${pageParams(url).slice(1)}`, null),
		api<Schemas['Structure']>('/structure', { fetch })
	]);
	const code = url.searchParams.get('elenco') ?? lists[0]?.code ?? '';
	const list = lists.find((l) => l.code === code) ?? null;
	// i filtri come nell'indirizzo (`params`) e come li vuole l'API (`query`)
	const params: Partial<Record<ListKey, string>> = {};
	const query: Partial<Record<ListKey, string>> = {};
	for (const key of LIST_KEYS) {
		const value = url.searchParams.get(key);
		if (!value) continue;
		params[key] = value;
		if (BOOL_KEYS.includes(key)) query[key] = String(value === '1' || value === 'true');
		else if (CENTS_KEYS.includes(key)) query[key] = String(toCents(value));
		else query[key] = value;
	}
	const page = url.searchParams.get('pagina') ?? '1';
	const needs = (filter: string) => list?.filters.includes(filter) ?? false;
	const [
		spaces,
		bodies,
		accounts,
		tags,
		centers,
		relationshipTypes,
		categories,
		subjects,
		preview
	] = await Promise.all([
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
		needs('category') ? optional<Schemas['RevenueCategory'][]>('/revenue-categories', []) : [],
		// il nome del soggetto scelto, per il chip del filtro
		needs('party') && query.party_id
			? api<Schemas['MovementPage']>(`/movements?party_id=${query.party_id}&per_page=1`, {
					fetch
				})
					.then((p) => p.subjects)
					.catch(unlessForbidden([]))
			: [],
		list && !url.searchParams.get('vista')
			? api<Schemas['ListPreview']>(
					`/lists/${code}/preview?${new URLSearchParams({ ...query, page, per_page: '25' })}`,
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
		query,
		preview,
		exports,
		structure,
		options: { spaces, bodies, accounts, tags, centers, relationshipTypes, categories, subjects },
		template: url.searchParams.get('modello') ?? '',
		view: url.searchParams.get('vista') ?? ''
	};
};
