import { error } from '@sveltejs/kit';
import { api, ApiError, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** La prenotazione del link firmato dell'email: senza accesso, basta il link. */
export const load: PageLoad = async ({ fetch, params, url }) => {
	const f = url.searchParams.get('f') ?? '';
	try {
		const booking = await api<Schemas['ManagedBooking']>(
			`/public/bookings/${encodeURIComponent(params.code)}?${new URLSearchParams({ f })}`,
			{ fetch }
		);
		return { booking, f };
	} catch (e) {
		if (e instanceof ApiError && e.status === 404) error(404);
		throw e;
	}
};
