import { api, ApiError, type Schemas, unlessForbidden } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';
import type { PageLoad } from './$types';

/** L'esportazione personalizzata: la richiesta OData (`?q=`), il catalogo e l'anteprima. Con
 * `?modello=` si modifica un modello salvato. */
export const load: PageLoad = async ({ fetch, url }) => {
	const [catalog, exports] = await Promise.all([
		api<Schemas['QueryEntity'][]>('/queries/catalog', { fetch }),
		api<Schemas['Exports']>('/exports', { fetch }).catch(unlessForbidden(null))
	]);
	const template = exports?.templates.find((t) => t.id === url.searchParams.get('modello')) ?? null;
	const saved = (template?.filters as { q?: string } | undefined)?.q;
	const q = url.searchParams.get('q') ?? saved ?? catalog.find((e) => e.root)?.name ?? '';
	const preview = q
		? await api<Schemas['QueryPreview']>(`/queries/preview?${new URLSearchParams({ q })}`, {
				fetch
			})
				.then((table) => ({ table, error: null }))
				.catch((e) => ({
					table: null,
					error:
						e instanceof ApiError
							? [e.message, e.detail].filter(Boolean).join(' ')
							: m.error_internal()
				}))
		: { table: null, error: null };
	return { catalog, exports, template, q, preview };
};
