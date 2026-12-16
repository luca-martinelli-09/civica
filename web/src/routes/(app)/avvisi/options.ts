import { api, type Schemas } from '#lib/api.js';

/** Fra cosa si sceglie il pubblico di un avviso. */
export async function audienceOptions(fetch: typeof globalThis.fetch) {
	const [units, offers, groups] = await Promise.all([
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['StandingGroup'][]>('/standing-groups', { fetch })
	]);
	return { section: units, offer: offers, group: groups };
}
export type AudienceOptions = Awaited<ReturnType<typeof audienceOptions>>;
