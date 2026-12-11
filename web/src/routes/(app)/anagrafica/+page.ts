import { api, ApiError, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';
import { apiFilters, type FilterData } from './filters.js';

/** La pagina dell'elenco sta in `pagina` (come nelle altre liste): all'API va come `page`. */
const paged = (url: URL) => {
	const n = Number(url.searchParams.get('pagina'));
	return n > 1 ? `&page=${n}` : '';
};

/** Le scelte di un filtro: senza permesso (o senza il modulo) il filtro non c'è. */
const optional = <T>(promise: Promise<T[]>) =>
	promise.catch((e) => {
		if (e instanceof ApiError && (e.status === 403 || e.status === 404)) return [] as T[];
		throw e;
	});

/** L'ordine delle colonne (`?ordine=`) nei nomi dell'API; le organizzazioni si ordinano qui. */
const PERSON_SORT: Record<string, string> = {
	nome: 'last_name',
	nascita: 'birth_date',
	comune: 'city'
};
function sortOf(url: URL, names: Record<string, string>) {
	const raw = url.searchParams.get('ordine') ?? '';
	const key = names[raw.replace(/^-/, '')];
	return key ? `&sort=${raw.startsWith('-') ? '-' : ''}${key}` : '';
}

export const load: PageLoad = async ({ fetch, url }) => {
	const tipo = url.searchParams.get('tipo');
	const query = apiFilters(url).toString();
	const get = <T>(path: string) => optional(api<T[]>(path, { fetch }));
	const options = Promise.all([
		get<Schemas['Member']>('/memberships'),
		get<Schemas['MembershipType']>('/membership-types'),
		get<Schemas['Offer']>('/offers'),
		get<Schemas['StandingGroup']>('/standing-groups'),
		get<Schemas['ConsentKind']>('/consent-kinds'),
		get<Schemas['FieldGroup']>('/custom-fields?entity=party'),
		get<Schemas['OptionList']>('/option-lists'),
		get<string>('/parties/cities')
	]).then(([members, types, offers, groups, kinds, fieldGroups, lists, cities]): FilterData => ({
		members,
		types,
		offers,
		groups,
		kinds,
		fieldGroups,
		lists,
		cities
	}));
	// ogni tipo ha il suo elenco, con le sue colonne; «Tutti» è l'elenco unico
	if (tipo === 'persone') {
		const [people, filters] = await Promise.all([
			api<Schemas['Page_PersonRow']>(`/persons?${query}${sortOf(url, PERSON_SORT)}${paged(url)}`, {
				fetch
			}),
			options
		]);
		return { kind: 'person' as const, people, filters };
	}
	if (tipo === 'organizzazioni') {
		const [organizations, filters] = await Promise.all([
			api<Schemas['Organization'][]>(`/organizations?${query}`, { fetch }),
			options
		]);
		return { kind: 'organization' as const, organizations, filters };
	}
	const [parties, filters] = await Promise.all([
		api<Schemas['Page_PartyRow']>(
			`/parties?${query}${sortOf(url, { nome: 'name' })}${paged(url)}`,
			{
				fetch
			}
		),
		options
	]);
	return { kind: null, parties, filters };
};
