import type { Schemas } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';
import { getLocale } from '#lib/paraglide/runtime.js';
import { slug } from '#lib/slug.js';

/** Moduli di partecipazione di eventi e spazi: campi in più per ordine o per partecipante. */
export type ParticipationForm = Schemas['ParticipationForm'];
export type FormField = Schemas['FormField'];
export type Answers = Record<string, unknown>;
export type AttendeeInput = { first_name: string; last_name: string; answers: Answers };

export const fieldTypes: Record<string, () => string> = {
	text: m.pform_type_text,
	long_text: m.pform_type_long_text,
	number: m.pform_type_number,
	date: m.pform_type_date,
	boolean: m.pform_type_boolean,
	choice: m.pform_type_choice,
	email: m.pform_type_email,
	phone: m.pform_type_phone
};

export const emptyForm = (): ParticipationForm => ({ attendees: false, fields: [] });

/** Il modulo da salvare: chiave stabile dall'etichetta per i campi nuovi, e campi per
 * partecipante solo se si chiedono i partecipanti. */
export function withKeys(form: ParticipationForm): ParticipationForm {
	const used = new Set(form.fields.map((f) => f.key).filter(Boolean));
	const fields = form.fields.map((f) => {
		let key = f.key;
		if (!key) {
			const base =
				slug(f.label)
					.replace(/-/g, '_')
					.replace(/^[^a-z]+/, '') || 'campo';
			key = base;
			for (let n = 2; used.has(key); n++) key = `${base}_${n}`;
			used.add(key);
		}
		return {
			...f,
			key,
			options: f.type === 'choice' ? (f.options ?? []).map((o) => o.trim()).filter(Boolean) : [],
			scope: form.attendees ? (f.scope ?? 'order') : 'order'
		};
	});
	return { attendees: form.attendees, fields };
}

/** Il valore di una risposta come si legge. */
export const shown = (f: FormField, v: unknown) =>
	v === true
		? m.pform_yes()
		: f.type === 'date' && typeof v === 'string'
			? new Date(`${v}T12:00:00`).toLocaleDateString(getLocale())
			: String(v);

/** Le risposte in una riga: «Taglia: M · Squadra: Leoni». */
export function answersText(form: ParticipationForm | undefined, answers: unknown): string {
	const given = (answers ?? {}) as Answers;
	return (form?.fields ?? [])
		.filter((f) => given[f.key] !== undefined && given[f.key] !== null)
		.map((f) => `${f.label}: ${shown(f, given[f.key])}`)
		.join(' · ');
}

/** Corpo da mandare: i partecipanti solo se il modulo li chiede. */
export const attendeesFor = (form: ParticipationForm, attendees: AttendeeInput[]) =>
	(form.attendees ? attendees : []) as Schemas['Attendee'][];
