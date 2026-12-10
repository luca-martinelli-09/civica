import type { Schemas } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';

/** L'effetto di una regola di prezzo, com'è nello schema (libero) dell'API. */
export type Effect = {
	percent?: number;
	amount?: number;
	max?: number;
	formula?: string;
	tiers?: { by: string; steps: { from: number; percent?: number; amount?: number }[] };
};

const fixedLabels: Record<string, () => string> = {
	'person.age': m.prule_field_person_age,
	'person.birth_year': m.prule_field_person_birth_year,
	'enrollment.siblings': m.prule_field_siblings,
	'enrollment.person_enrollments': m.prule_field_person_enrollments
};

/** Il nome leggibile di un campo delle condizioni. */
export function fieldLabel(catalog: Schemas['CatalogField'][], field: string) {
	const f = catalog.find((c) => c.field === field);
	if (field.startsWith('enrollment.choices.') && f?.label)
		return m.prule_field_choices({ name: f.label });
	return fixedLabels[field]?.() ?? f?.label ?? field;
}
