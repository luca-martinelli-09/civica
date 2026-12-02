import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Il QR del bene porta qui col codice: si apre la sua scheda. */
export const load: PageLoad = async ({ fetch, params }) => {
	const { asset } = await api<Schemas['AssetDetail']>(`/assets/${params.code}`, { fetch });
	redirect(307, resolve('/(app)/inventario/[id]', { id: asset.id }));
};
