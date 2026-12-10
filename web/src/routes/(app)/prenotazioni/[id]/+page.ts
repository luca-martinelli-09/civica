import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [booking, spaces] = await Promise.all([
		api<Schemas['Booking']>(`/bookings/${params.id}`, { fetch }),
		api<Schemas['BookableSpace'][]>('/bookable-spaces', { fetch })
	]);
	return { booking, space: spaces.find((s) => s.id === booking.space_id) };
};
