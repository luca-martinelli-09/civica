import type { Schemas } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';

type Field = Schemas['WalletField'];

/** I dati della tessera che il pass può mostrare, con l'etichetta predefinita (la stessa del server). */
export const fieldLabels: Record<Field, () => string> = {
	number: m.wallet_field_number,
	category: m.wallet_field_category,
	valid_until: m.wallet_field_valid_until,
	member_since: m.wallet_field_member_since,
	year: m.wallet_field_year
};

export const fields = Object.keys(fieldLabels) as Field[];

/** Dati d'esempio per l'anteprima. */
export const sample: Record<Field, string> & { name: string } = {
	name: 'Maria Rossi',
	number: '128',
	category: 'Ordinario',
	valid_until: '31/12/2027',
	member_since: '15/09/2019',
	year: '2027'
};
