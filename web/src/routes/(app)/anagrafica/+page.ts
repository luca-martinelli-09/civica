import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Il filtro del tipo nell'indirizzo (`?tipo=`) e il suo valore nell'API. */
const KINDS = { persone: 'person', organizzazioni: 'organization' } as const;

/** I parametri dell'indirizzo che passano all'API. */
const pick = (url: URL, keys: string[]) =>
	new URLSearchParams(
		keys.flatMap((k) => {
			const v = url.searchParams.get(k);
			return v ? [[k, v]] : [];
		})
	);

/** La pagina dell'elenco sta in `pagina` (come nelle altre liste): all'API va come `page`. */
const paged = (url: URL) => {
	const n = Number(url.searchParams.get('pagina'));
	return n > 1 ? `&page=${n}` : '';
};

export const load: PageLoad = async ({ fetch, url }) => {
	const tipo = url.searchParams.get('tipo');
	const kind = tipo && tipo in KINDS ? KINDS[tipo as keyof typeof KINDS] : null;
	// ogni tipo ha il suo elenco, con le sue colonne; «Tutti» è l'elenco unico
	if (kind === 'person')
		return {
			kind,
			people: await api<Schemas['Page_PersonRow']>(
				`/persons?${pick(url, ['q', 'sort'])}${paged(url)}`,
				{ fetch }
			)
		};
	if (kind === 'organization')
		return {
			kind,
			q: url.searchParams.get('q') ?? '',
			organizations: await api<Schemas['Organization'][]>(`/organizations?${pick(url, ['q'])}`, {
				fetch
			})
		};
	return {
		kind,
		parties: await api<Schemas['Page_PartyRow']>(`/parties?${pick(url, ['q'])}${paged(url)}`, {
			fetch
		})
	};
};
