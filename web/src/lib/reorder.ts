/** Una copia di `list` con l'elemento in `from` spostato in `to` (indici fuori dall'elenco: copia uguale). */
export function moveItem<T>(list: readonly T[], from: number, to: number): T[] {
	const next = [...list];
	if (from < 0 || from >= list.length || to < 0 || to >= list.length) return next;
	const [item] = next.splice(from, 1);
	next.splice(to, 0, item);
	return next;
}

/**
 * Dove va la riga trascinata: quante delle altre righe hanno la metà sopra il puntatore. Con le
 * metà la riga non salta avanti e indietro anche se le righe hanno altezze diverse.
 */
export function dropIndex(mids: readonly number[], from: number, y: number): number {
	return mids.filter((mid, i) => i !== from && y > mid).length;
}
