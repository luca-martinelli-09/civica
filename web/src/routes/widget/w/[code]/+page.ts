import { error } from '@sveltejs/kit';
import { api, ApiError, type Schemas } from '#lib/api.js';
import { previewWidget } from '#lib/widget.js';
import type { PageLoad } from './$types';

/**
 * Un widget configurato per i siti autorizzati: cosa mostra e con che stile. Il codice
 * `anteprima` mostra il widget descritto in `?w=` (l'anteprima delle impostazioni, mai salvata).
 */
export const load: PageLoad = async ({ fetch, params, url }) => {
	let widget: Schemas['Widget'];
	try {
		widget =
			params.code === 'anteprima'
				? previewWidget(url.searchParams.get('w'))
				: await api<Schemas['Widget']>(`/public/widgets/${encodeURIComponent(params.code)}`, {
						fetch
					});
	} catch (e) {
		if (e instanceof ApiError && e.status === 404) error(404);
		throw e;
	}
	// uno spazio per codice, o tutti quelli con un tag (`#eventi`)
	const target = widget.target;
	const only = (list: Schemas['BookableSpace'][]) =>
		!target
			? list
			: target.startsWith('#')
				? list.filter((x) => x.tags.includes(target.slice(1).toLowerCase()))
				: list.filter((x) => x.code === target);
	if (widget.kind === 'spaces') {
		// uno spazio per codice si chiede da solo: così vale anche se è nascosto
		const query =
			target && !target.startsWith('#') ? `?${new URLSearchParams({ space: target })}` : '';
		return {
			widget,
			spaces: only(
				await api<Schemas['BookableSpace'][]>(`/public/bookable-spaces${query}`, { fetch })
			)
		};
	}
	return { widget, offers: await api<Schemas['PortalOffer'][]>('/public/offers', { fetch }) };
};
