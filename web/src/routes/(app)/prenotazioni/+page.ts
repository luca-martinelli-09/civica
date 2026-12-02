import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Le prenotazioni del periodo scelto (da oggi per una settimana), anche annullate e rifiutate. */
export const load: PageLoad = async ({ fetch, url }) => {
	const today = new Date().toLocaleDateString('sv');
	const from = url.searchParams.get('dal') ?? today;
	const plusWeek = new Date(new Date(`${from}T12:00:00`).getTime() + 6 * 86_400_000);
	const to = url.searchParams.get('al') ?? plusWeek.toLocaleDateString('sv');
	const start = new Date(`${from}T00:00:00`);
	const end = new Date(new Date(`${to}T00:00:00`).getTime() + 86_400_000);
	const [spaces, bookings] = await Promise.all([
		api<Schemas['BookableSpace'][]>('/bookable-spaces', { fetch }),
		api<Schemas['Booking'][]>(
			`/bookings?${new URLSearchParams({ from: start.toISOString(), to: end.toISOString(), closed: 'true' })}`,
			{ fetch }
		)
	]);
	return { spaces, bookings, from, to };
};
