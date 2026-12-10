import { api, type Schemas } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';

const stateLabels: Record<string, () => string> = {
	requested: m.practice_state_requested,
	confirmed: m.practice_state_confirmed,
	done: m.practice_state_done,
	paid: m.practice_state_paid,
	proposed: m.practice_state_proposed,
	signed: m.practice_state_signed,
	granted: m.practice_state_granted,
	denied: m.practice_state_denied,
	applied: m.practice_state_applied,
	reported: m.practice_state_reported
};
export const stateLabel = (s: string) => stateLabels[s]?.() ?? s;

/** Tipi, controparti ed enti per il modulo della pratica. */
export async function practiceOptions(fetch: typeof globalThis.fetch) {
	const [types, organizations, entities] = await Promise.all([
		api<Schemas['PracticeType'][]>('/practice-types', { fetch }),
		api<Schemas['Organization'][]>('/organizations', { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch })
	]);
	return {
		types,
		organizations,
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name }))
	};
}
