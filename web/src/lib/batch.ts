import { api, translateErrorCode, UserError, type Schemas } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';

/**
 * Un'azione in blocco sull'API (risposta `BatchOutcome`): restituisce gli id saltati, che la
 * pagina lascia selezionati; se ce ne sono, dopo `onskipped` (di solito il ricaricamento) un
 * errore ne dice quanti e il motivo del primo.
 */
export async function batch(
	path: string,
	body: unknown,
	onskipped?: (ids: string[]) => void | Promise<void>
): Promise<string[]> {
	const { skipped } = await api<Schemas['BatchOutcome']>(path, { method: 'POST', body });
	const ids = skipped.map((s) => s.id);
	if (!skipped.length) return ids;
	await onskipped?.(ids);
	throw new UserError(
		m.batch_skipped({ count: skipped.length, error: translateErrorCode(skipped[0].reason) })
	);
}
