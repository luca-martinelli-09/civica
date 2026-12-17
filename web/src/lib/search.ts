import { api, type Schemas } from '#lib/api.js';
import { date } from '#lib/format.js';
import type { ComboItem } from '#lib/components/app/combobox.svelte';
import { m } from '#lib/paraglide/messages.js';

/** Ricerche per le combobox: voce con etichetta e dettaglio, più l'oggetto trovato. */
export type Found<T> = ComboItem & { row: T };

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

/**
 * Chi può insegnare, per nome. Chi vede l'anagrafica cerca fra tutte le persone; chi vede solo le
 * attività sceglie fra i collaboratori e gli insegnanti dei corsi.
 */
export const searchTeachers = async (q: string, signal: AbortSignal) => {
	const words = q.toLowerCase().split(/\s+/).filter(Boolean);
	return (await api<Schemas['Teacher'][]>('/teachers', { signal }))
		.filter((t) => words.every((w) => t.name.toLowerCase().includes(w)))
		.map((t) =>
			personItem({ id: t.person_id, first_name: t.name, last_name: '' } as Schemas['PersonRow'])
		);
};

export const organizationItem = (o: Schemas['Organization']): Found<Schemas['Organization']> => ({
	value: o.id ?? '',
	label: o.name,
	hint: [o.kind, o.vat_number ?? o.tax_code].filter(Boolean).join(' · '),
	row: o
});

/** Organizzazioni dell'ente per nome o codice fiscale. */
export const searchOrganizations = async (q: string, signal: AbortSignal) =>
	(
		await api<Schemas['Page_Organization']>(`/organizations?${new URLSearchParams({ q })}`, {
			signal
		})
	).items.map(organizationItem);

export const partyItem = (p: Schemas['PartyRow']): Found<Schemas['PartyRow']> => ({
	value: p.id,
	label: p.display_name,
	hint: [p.kind === 'organization' ? m.parties_organization() : m.parties_person(), p.tax_code]
		.filter(Boolean)
		.join(' · '),
	row: p
});

/** Persone e organizzazioni dell'ente (l'anagrafica unica) per nome, codice fiscale o email. */
export const searchParties = async (q: string, signal: AbortSignal) =>
	(
		await api<Schemas['Page_PartyRow']>(`/parties?${new URLSearchParams({ q })}`, { signal })
	).items.map(partyItem);
