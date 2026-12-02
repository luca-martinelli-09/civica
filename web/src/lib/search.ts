import { api, type Schemas } from '#lib/api.js';
import type { ComboItem } from '#lib/components/app/combobox.svelte';
import { getLocale } from '#lib/paraglide/runtime.js';

/** Ricerche per le combobox: voce con etichetta e dettaglio, più l'oggetto trovato. */
export type Found<T> = ComboItem & { row: T };

const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());

export const personItem = (p: Schemas['PersonRow']): Found<Schemas['PersonRow']> => ({
	value: p.id,
	label: `${p.first_name} ${p.last_name}`,
	hint: [p.birth_date && date(p.birth_date), p.tax_code, p.city].filter(Boolean).join(' · '),
	row: p
});

/** Persone dell'ente per nome, codice fiscale, email o telefono (stessa ricerca del Ctrl+K). */
export const searchPersons = async (q: string, signal: AbortSignal) =>
	(await api<Schemas['PersonRow'][]>(`/search?${new URLSearchParams({ q })}`, { signal })).map(
		personItem
	);

export const organizationItem = (o: Schemas['Organization']): Found<Schemas['Organization']> => ({
	value: o.id ?? '',
	label: o.name,
	hint: [o.kind, o.vat_number ?? o.tax_code].filter(Boolean).join(' · '),
	row: o
});

/** Organizzazioni dell'ente per nome o codice fiscale. */
export const searchOrganizations = async (q: string, signal: AbortSignal) =>
	(
		await api<Schemas['Organization'][]>(`/organizations?${new URLSearchParams({ q })}`, {
			signal
		})
	).map(organizationItem);
