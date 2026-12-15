import { api, ApiError, type Schemas } from '#lib/api.js';
import { reminderTemplates, type DunningPolicy } from '#lib/reminders.js';
import type { PageLoad } from './$types';

/** Quanti giorni guarda l'elenco dei prossimi invii. */
const AHEAD = 14;

export const load: PageLoad = async ({ fetch }) => {
	const [branding, types, upcoming, log] = await Promise.all([
		api<Schemas['Branding'][]>('/branding', { fetch }),
		api<Schemas['DocumentType'][]>('/document-types', { fetch }),
		api<Schemas['UpcomingReminder'][]>('/reminders/preview', {
			method: 'POST',
			body: { days: AHEAD },
			fetch
		}),
		// senza il permesso sul registro delle email la sezione non c'è
		api<Schemas['SentEmailPage']>(
			`/sent-emails?per_page=10&template=${Object.keys(reminderTemplates).join(',')}`,
			{ fetch }
		).catch((e) => {
			if (e instanceof ApiError && e.status === 403) return null;
			throw e;
		})
	]);
	const entities = await Promise.all(
		branding.map(async (e) => ({
			id: e.legal_entity_id,
			name: e.name,
			policy: await api<DunningPolicy | null>(
				`/legal-entities/${e.legal_entity_id}/dunning-policy`,
				{ fetch }
			)
		}))
	);
	return {
		ahead: AHEAD,
		entities,
		types: types.filter((t) => t.active && t.has_expiry),
		upcoming,
		log
	};
};
