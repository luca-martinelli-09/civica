import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** I filtri dall'indirizzo (`?tipo=`, `?stato=`…) nei nomi dell'API. */
const FILTERS: [string, string][] = [
	['tipo', 'kind'],
	['stato', 'status'],
	['destinatario', 'party_id'],
	['dal', 'from'],
	['al', 'to'],
	['cerca', 'q']
];
/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	numero: 'number',
	data: 'date',
	destinatario: 'recipient',
	importo: 'amount'
};

/** Fatture (emesse e in bozza) e preventivi dell'ente, a pagine, con le entità che li emettono. */
export const load: PageLoad = async ({ fetch, url }) => {
	const p = url.searchParams;
	const query = new URLSearchParams();
	for (const [k, name] of FILTERS) if (p.get(k)) query.set(name, p.get(k)!);
	const cents = (v: string) => String(Math.round(Number(v) * 100));
	if (p.get('importo_da')) query.set('amount_min', cents(p.get('importo_da')!));
	if (p.get('importo_a')) query.set('amount_max', cents(p.get('importo_a')!));
	if (p.get('email')) query.set('emailed', String(p.get('email') === '1'));
	const sort = p.get('ordine') ?? '';
	const key = SORTS[sort.replace(/^-/, '')];
	if (key) query.set('sort', `${sort.startsWith('-') ? '-' : ''}${key}`);
	const [documents, branding] = await Promise.all([
		api<Schemas['BillingDocumentPage']>(`/billing-documents?${query}${pageParams(url)}`, {
			fetch
		}),
		api<Schemas['Branding'][]>('/branding', { fetch })
	]);
	return {
		documents,
		entities: branding.map((e) => ({ id: e.legal_entity_id, name: e.name }))
	};
};
