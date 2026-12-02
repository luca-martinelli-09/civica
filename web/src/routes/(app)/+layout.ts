import { redirect } from '@sveltejs/kit';
import { api, ApiError, type Me, type Schemas } from '#lib/api.js';
import type { LayoutLoad } from './$types';

/** Back-office: serve la sessione; chi deve attivare la 2FA va solo alla pagina Sicurezza. */
export const load: LayoutLoad = async ({ fetch, url, parent }) => {
	// sui domini senza back-office si apre la pagina d'arrivo
	if (!(await parent()).site.backoffice) redirect(307, '/benvenuto');
	let me: Me;
	try {
		me = await api<Me>('/me', { fetch });
	} catch (e) {
		if (e instanceof ApiError && e.status === 401) redirect(307, '/login');
		throw e;
	}
	// chi non ha ruoli usa il portale delle famiglie
	if (me.roles.length === 0) redirect(307, '/portale');
	if (me.two_factor_setup_required) {
		if (url.pathname !== '/sicurezza') redirect(307, '/sicurezza');
		return { me, terms: [] as Schemas['TermLabel'][] };
	}
	// vocabolario dell'ente (§15.2), per le etichette di tutte le pagine
	return { me, terms: await api<Schemas['TermLabel'][]>('/terms', { fetch }) };
};
