import { api, type Schemas } from '#lib/api.js';
import type { ChoiceItem } from '#lib/components/app/choice.svelte';
import { m } from '#lib/paraglide/messages.js';

/** Le sezioni del rendiconto per cassa, coi nomi nella lingua di chi guarda. */
export const sectionLabel: Record<string, () => string> = {
	A: m.st_section_a,
	B: m.st_section_b,
	C: m.st_section_c,
	D: m.st_section_d,
	E: m.st_section_e,
	I: m.st_section_i,
	T: m.st_section_t
};

type Line = Schemas['ReportLine'];

/** Una voce scritta per intero: «Uscite · A) Attività di interesse generale · 2) Servizi». */
export const lineName = (l: Line) =>
	[l.side === 'in' ? m.st_incoming() : m.st_outgoing(), sectionLabel[l.section]?.(), l.label]
		.filter(Boolean)
		.join(' · ');

/** Le voci come scelte di un elenco in cui si cerca: il nome, e sotto il lato e la sezione. */
export const lineItems = (lines: Line[]): ChoiceItem[] =>
	lines.map((l) => ({
		value: l.code,
		label: l.label,
		hint: [l.side === 'in' ? m.st_incoming() : m.st_outgoing(), sectionLabel[l.section]?.()].join(
			' · '
		),
		keywords: l.code
	}));

/**
 * Dà una voce a dei movimenti: col tag che la porta (creato se non c'è), al posto dei tag che ne
 * portano un'altra.
 */
export async function assignLine(
	movements: { source: string; source_id: string }[],
	line: Line,
	tags: Schemas['Tag'][]
) {
	const id =
		tags.find((t) => t.report_line === line.code)?.id ??
		(
			await api<Schemas['Saved']>('/tags', {
				method: 'POST',
				body: {
					name: lineName(line),
					color: null,
					report_line: line.code
				} satisfies Schemas['TagInput']
			})
		).id;
	await api('/movements/classification', {
		method: 'POST',
		body: {
			movements,
			add_tag_ids: [id],
			remove_tag_ids: tags.filter((t) => t.report_line && t.id !== id).map((t) => t.id),
			cost_center_id: null,
			clear_cost_center: false
		} satisfies Schemas['ClassifyInput']
	});
}
