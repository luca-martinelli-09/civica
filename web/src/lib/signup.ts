import type { Schemas } from './api.ts';

/**
 * La registrazione delle famiglie a step, senza testi: i campi di ogni voce col nome che usa l'API,
 * cosa manca in uno step, lo step di un errore e il corpo da inviare.
 */

export type SignupStep = Schemas['PublicSignupStep'];
export type SignupItem = Schemas['PublicSignupItem'];

const ADDRESS = ['street', 'postal_code', 'city', 'province', 'country'] as const;
const TEXTS = [
	'first_name',
	'last_name',
	'email',
	'phone',
	'sex',
	'birth_date',
	'birth_place',
	'birth_country',
	'tax_code',
	'citizenship',
	...ADDRESS
] as const;

export type SignupForm = {
	person: Record<(typeof TEXTS)[number], string>;
	custom: Record<string, unknown>;
	/** Le informative accettate, per id. */
	consents: Record<string, boolean>;
};

/** Il modulo vuoto: i sì/no partono da «no», che è una risposta. */
export const emptySignup = (steps: SignupStep[]): SignupForm => ({
	person: {
		...(Object.fromEntries(TEXTS.map((f) => [f, ''])) as SignupForm['person']),
		country: 'IT'
	},
	custom: Object.fromEntries(
		steps
			.flatMap((s) => s.items)
			.flatMap((i) =>
				i.type === 'custom' && i.definition.type === 'boolean' ? [[i.definition.key, false]] : []
			)
	),
	consents: {}
});

/** I campi di una voce, coi nomi degli errori dell'API. */
export function itemFields(item: SignupItem): string[] {
	switch (item.type) {
		case 'field':
			return item.field === 'address' ? [...ADDRESS] : [item.field];
		case 'custom':
			return [`custom.${item.definition.key}`];
		case 'consent':
			return item.notices.map((n) => `consents.${n.id}`);
		case 'text':
			return [];
	}
}

const isEmpty = (v: unknown) =>
	v == null || (typeof v === 'string' && v.trim() === '') || (Array.isArray(v) && v.length === 0);

/** Gli obbligatori dello step ancora vuoti; nell'indirizzo provincia e paese restano facoltativi. */
export function missingFields(step: SignupStep, form: SignupForm): string[] {
	return step.items.flatMap((item) => {
		switch (item.type) {
			case 'field':
				return !item.required
					? []
					: itemFields(item).filter(
							(f) =>
								f !== 'province' &&
								f !== 'country' &&
								isEmpty(form.person[f as keyof SignupForm['person']])
						);
			case 'custom':
				return item.definition.required && isEmpty(form.custom[item.definition.key])
					? itemFields(item)
					: [];
			case 'consent':
				return item.required
					? item.notices.filter((n) => !form.consents[n.id]).map((n) => `consents.${n.id}`)
					: [];
			case 'text':
				return [];
		}
	});
}

/** Il primo step con uno di questi campi; -1 se non c'è. */
export const stepWith = (steps: SignupStep[], fields: string[]): number =>
	steps.findIndex((s) => s.items.some((i) => itemFields(i).some((f) => fields.includes(f))));

/** Il valore di un campo, per confrontarlo con quello di prima. */
export function fieldValue(form: SignupForm, field: string): string | undefined {
	const [group, key] = field.split(/\.(.*)/s);
	const value =
		group === 'custom' || group === 'consents'
			? form[group][key]
			: form.person[field as keyof SignupForm['person']];
	return JSON.stringify(value);
}

/** L'`id` del controllo di un campo nella pagina. */
export const signupControlId = (field: string): string =>
	field.replace(/^custom\./, 'cf-').replace(/^consents\./, 'consent-');

/** Solo i dati del flusso, senza i vuoti. */
export function formBody(steps: SignupStep[], form: SignupForm) {
	const items = steps.flatMap((s) => s.items);
	const asked = new Set(items.flatMap(itemFields));
	// il paese è già scelto: da solo non è un indirizzo
	const address = ADDRESS.some((f) => f !== 'country' && !isEmpty(form.person[f]));
	const person = Object.fromEntries(
		TEXTS.filter((f) => asked.has(f) && !isEmpty(form.person[f]))
			.filter((f) => f !== 'country' || address)
			.map((f) => {
				const value = form.person[f].trim();
				return [f, f === 'tax_code' || f === 'province' ? value.toUpperCase() : value];
			})
	);
	return {
		...person,
		custom: Object.fromEntries(
			Object.entries(form.custom).filter(([key, v]) => asked.has(`custom.${key}`) && !isEmpty(v))
		) as Record<string, never>,
		consents: Object.keys(form.consents).filter(
			(id) => form.consents[id] && asked.has(`consents.${id}`)
		)
	};
}

/** Ciò che si invia con la registrazione: nome, cognome ed email ci sono sempre. */
export const signupBody = (steps: SignupStep[], form: SignupForm): Schemas['FamilySignup'] => ({
	...formBody(steps, form),
	first_name: form.person.first_name.trim(),
	last_name: form.person.last_name.trim(),
	email: form.person.email.trim()
});
