import type { Schemas } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';

/** Il nome dei dati anagrafici che si possono chiedere nella registrazione, nell'ordine del menu. */
export const signupFields: Record<Schemas['SignupField'], () => string> = {
	first_name: m.person_first_name,
	last_name: m.person_last_name,
	email: m.login_email,
	sex: m.person_sex,
	birth_date: m.person_birth_date,
	birth_place: m.person_birth_place,
	birth_country: m.person_birth_country,
	citizenship: m.person_citizenship,
	tax_code: m.people_tax_code,
	phone: m.person_phone,
	address: m.person_section_address
};
