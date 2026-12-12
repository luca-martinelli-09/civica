/**
 * Lo stato «modificato» di un modulo: si confronta la fotografia dei valori di adesso con quella
 * dell'ultima versione salvata. Basta passare lo stato del modulo (`FormPage value`), senza
 * contare i tasti premuti: anche una scelta fatta in un menu fuori dal modulo conta, e chi
 * rimette il valore di prima torna a «nessuna modifica».
 */
export function snapshot(value: unknown): string {
	return JSON.stringify(value ?? null, (_key, v: unknown) => {
		if (typeof File !== 'undefined' && v instanceof File)
			return `file:${v.name}:${v.size}:${v.lastModified}`;
		if (v instanceof Set) return [...v];
		if (v instanceof Map) return Object.fromEntries(v);
		// le chiavi in ordine: lo stesso oggetto ricostruito non risulta cambiato
		if (v && typeof v === 'object' && !Array.isArray(v))
			return Object.fromEntries(
				Object.entries(v as Record<string, unknown>).sort(([a], [b]) => (a < b ? -1 : 1))
			);
		return v;
	});
}

/** Vero se i valori non sono più quelli della fotografia `saved`. */
export function changed(saved: string | null, value: unknown): boolean {
	return saved !== null && snapshot(value) !== saved;
}
