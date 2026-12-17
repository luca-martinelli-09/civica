import { redirect } from '@sveltejs/kit';
import { today } from '#lib/format.js';
import { toCents } from '#lib/revenue.js';
import { api, ApiError, type Schemas, unlessForbidden } from '#lib/api.js';
import { emptyParams, pageParams } from '#lib/filters.js';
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
	const asked = new URLSearchParams();
	for (const key of LIST_KEYS) {
		const value = url.searchParams.get(key);
		if (!value) continue;
		params[key] = value;
		if (BOOL_KEYS.includes(key)) asked.set(key, String(value === '1' || value === 'true'));
		else if (CENTS_KEYS.includes(key)) asked.set(key, String(toCents(value)));
		else asked.set(key, value);
	}
	const query: Partial<Record<ListKey | 'empty', string>> = Object.fromEntries(emptyParams(asked));
	const page = url.searchParams.get('pagina') ?? '1';
	const needs = (filter: string) => list?.filters.includes(filter) ?? false;
	const [spaces, bodies, accounts, tags, centers, relationshipTypes, categories, subjects] =
		await Promise.all([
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
				: []
		]);

	// i filtri obbligatori (ente, periodo, spazio…): quelli con un solo valore possibile, e il
	// periodo come anno in corso, si scelgono da soli; gli altri si chiedono prima dell'anteprima
	const view = url.searchParams.get('vista') ?? '';
	const only = (rows: { id?: string | null }[]) => (rows.length === 1 ? rows[0].id : null);
	const year = today().slice(0, 4);
	const defaults: Record<string, () => Partial<Record<ListKey, string | null | undefined>>> = {
		legal_entity: () => ({ legal_entity_id: only(structure.legal_entities) }),
		affiliation_body: () => ({ affiliation_body_id: only(bodies) }),
		space: () => ({ space_id: only(spaces) }),
		period: () => ({ from: `${year}-01-01`, to: `${year}-12-31` })
	};
	const filled = new URLSearchParams(url.searchParams);
	let chosen = false;
	const missing: string[] = [];
	for (const r of list && !view ? list.required : []) {
		const keys = r === 'period' ? (['from', 'to'] as const) : ([`${r}_id`] as ListKey[]);
		if (keys.every((k) => params[k])) continue;
		const values = defaults[r]?.() ?? {};
		if (keys.every((k) => params[k] || values[k])) {
			for (const k of keys) if (!params[k]) filled.set(k, values[k]!);
			chosen = true;
		} else missing.push(r);
	}
	if (chosen) {
		filled.set('elenco', code);
		filled.delete('pagina');
		redirect(307, `${url.pathname}?${filled}`);
	}

	const preview =
		list && !view && !missing.length
			? await api<Schemas['ListPreview']>(
					`/lists/${code}/preview?${new URLSearchParams({ ...query, page, per_page: '25' })}`,
					{ fetch }
				)
					.then((p) => ({ table: p, error: null }))
					.catch((e) => ({
						table: null,
						// il motivo dato dall'API (es. «filtro obbligatorio: …») dice cosa sistemare
						error:
							e instanceof ApiError
								? e.detail && ['export.invalid', 'query.field_unknown'].includes(e.code)
									? `${e.message} ${e.detail}`
									: e.message
								: m.error_internal()
					}))
			: { table: null, error: null };
	return {
		lists,
		list,
		params,
		query,
		preview,
		missing,
		exports,
		structure,
		options: { spaces, bodies, accounts, tags, centers, relationshipTypes, categories, subjects },
		template: url.searchParams.get('modello') ?? '',
		view
	};
};
