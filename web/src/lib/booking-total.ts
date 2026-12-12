/**
 * Il totale di una prenotazione mentre la si compone: con un tariffario sono le tariffe scelte
 * (quantità per prezzo della tariffa), altrimenti il prezzo dei turni (`null` finché non se ne
 * sceglie uno). Zero vuol dire gratis: si prenota e basta, senza pagamento.
 */
export const bookingTotal = (
	prices: { code: string; amount_cents: number }[],
	tickets: { code: string; quantity: number }[],
	amount: number | null
): number | null =>
	prices.length
		? tickets.reduce(
				(sum, t) => sum + (prices.find((p) => p.code === t.code)?.amount_cents ?? 0) * t.quantity,
				0
			)
		: amount;
