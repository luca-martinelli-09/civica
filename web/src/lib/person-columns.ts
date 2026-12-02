import { m } from '#lib/paraglide/messages.js';

/** Colonne di esportazione e import delle persone (backend/src/person_io.rs, `COLUMNS`). */
export const personColumns = [
	['last_name', m.person_last_name],
	['first_name', m.person_first_name],
	['tax_code', m.people_tax_code],
	['birth_date', m.person_birth_date],
	['sex', m.person_sex],
	['birth_place', m.person_birth_place],
	['citizenship', m.person_citizenship],
	['email', m.login_email],
	['phone', m.person_phone],
	['street', m.person_street],
	['postal_code', m.person_postal_code],
	['city', m.people_city],
	['province', m.person_province],
	['country', m.person_country]
] as const;

export const columnLabel = (field: string) =>
	personColumns.find(([key]) => key === field)?.[1]() ?? field;
