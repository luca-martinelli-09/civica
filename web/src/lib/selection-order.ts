/**
 * Le chiavi scelte nell'ordine dell'elenco: quelle visibili seguono le righe, le altre (scelte in
 * un'altra pagina) restano al loro posto.
 */
export function inListOrder(selected: string[], shown: string[]): string[] {
	const picked = new Set(selected);
	const visible = new Set(shown);
	const ordered = shown.filter((k) => picked.has(k)).values();
	return selected.map((k) => (visible.has(k) ? ordered.next().value! : k));
}
