import type { Schemas } from '#lib/api.js';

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
