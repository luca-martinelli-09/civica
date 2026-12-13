import { api, type Schemas } from '#lib/api.js';

/** Salva contatti principali e indirizzo: il server li vuole tutti, si parte da quelli di adesso. */
export const saveProfile = (
	p: Schemas['PortalProfile'],
	change: Partial<Schemas['PortalProfileInput']>
) =>
	api(`/portal/people/${p.person.id}/profile`, {
		method: 'PUT',
		body: {
			email: p.email,
			phone: p.phone,
			street: p.street,
			postal_code: p.postal_code,
			city: p.city,
			province: p.province,
			country: p.country,
			...change
		} satisfies Schemas['PortalProfileInput']
	});
