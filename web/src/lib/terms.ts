import type { Schemas } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';

export type Term = 'section' | 'offer' | 'participant' | 'staff' | 'occurrence' | 'event' | 'space';

/** Termini predefiniti dell'interfaccia: [singolare, plurale]. */
export const defaultTerms: Record<Term, () => [string, string]> = {
	section: () => [m.term_section_one(), m.term_section_other()],
	offer: () => [m.term_offer_one(), m.term_offer_other()],
	participant: () => [m.term_participant_one(), m.term_participant_other()],
	staff: () => [m.term_staff_one(), m.term_staff_other()],
	occurrence: () => [m.term_occurrence_one(), m.term_occurrence_other()],
	event: () => [m.term_event_one(), m.term_event_other()],
	space: () => [m.term_space_one(), m.term_space_other()]
};

/**
 * Etichetta di un termine (analisi §15.2): prima quella dell'unità, poi quella dell'ente, poi il
 * termine predefinito. Le etichette vengono da `/terms`, caricate col layout del back-office.
 */
export function term(
	labels: Schemas['TermLabel'][],
	key: Term,
	opts: { plural?: boolean; section?: string | null } = {}
): string {
	const found =
		(opts.section && labels.find((l) => l.term === key && l.section_id === opts.section)) ||
		labels.find((l) => l.term === key && !l.section_id);
	const [one, other] = found ? [found.singular, found.plural] : defaultTerms[key]();
	return opts.plural ? other : one;
}
