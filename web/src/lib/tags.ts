/**
 * I tag come li salva l'API (`clean_tags`): senza spazi ai lati, in minuscolo, senza doppioni.
 * `addTags` aggiunge il testo scritto o incollato, anche più tag separati da virgole.
 */
export function addTags(list: string[], text: string): string[] {
	const out = [...list];
	for (const raw of text.split(',')) {
		const t = raw.trim().toLowerCase();
		if (t && !out.includes(t)) out.push(t);
	}
	return out;
}
