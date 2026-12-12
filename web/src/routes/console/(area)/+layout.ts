import { redirect } from '@sveltejs/kit';
import { api, ApiError, type Schemas } from '#lib/api.js';
import type { LayoutLoad } from './$types';

/** La console: serve la sessione completa dell'operatore, se no si passa dall'accesso. */
export const load: LayoutLoad = async ({ fetch }) => {
	let me: Schemas['OperatorMe'];
	try {
		me = await api<Schemas['OperatorMe']>('/platform/me', { fetch });
	} catch (e) {
		if (e instanceof ApiError && e.status === 401) redirect(307, '/console/accesso');
		throw e;
	}
	if (me.stage !== 'active') redirect(307, '/console/accesso');
	return { me };
};
