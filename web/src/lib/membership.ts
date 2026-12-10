import type { Schemas } from '#lib/api.js';
import type { ComboItem } from '#lib/components/app/combobox.svelte';

/** Nome di una categoria di socio: dal suo tipo di tessera se noto, altrimenti dal primo tipo che
 * la conosce; il codice se nessuno la conosce (categorie di tessere vecchie). */
export function categoryName(
	types: Schemas['MembershipType'][],
	code: string | null | undefined,
	typeId?: string | null
): string {
	if (!code) return '';
	const own = types.find((t) => t.id === typeId)?.categories.find((c) => c.code === code);
	return (own ?? types.flatMap((t) => t.categories).find((c) => c.code === code))?.name ?? code;
}

/** Chi entra fra i soci: una persona, o un ente col suo rappresentante (se l'entità li ammette). */
export type Admittee = {
	kind: 'person' | 'organization';
	person: Schemas['PersonRow'] | null;
	organization: ComboItem | null;
	representative: Schemas['PersonRow'] | null;
};

export const noAdmittee = (): Admittee => ({
	kind: 'person',
	person: null,
	organization: null,
	representative: null
});

/** I campi del socio per l'ammissione e la domanda: il soggetto e, per un ente, il rappresentante. */
export const admitteeBody = (a: Admittee) =>
	a.kind === 'organization'
		? {
				party_id: a.organization?.value ?? '',
				representative_person_id: a.representative?.id ?? null
			}
		: { party_id: a.person?.id ?? '', representative_person_id: null };
