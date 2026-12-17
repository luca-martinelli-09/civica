import type { HandleClientError } from '@sveltejs/kit/hooks';
import { ApiError } from '#lib/api.js';

/**
 * Un rifiuto o un «non trovato» dell'API durante il caricamento tengono il loro stato: la pagina
 * d'errore dice cosa è successo invece di «qualcosa non ha funzionato».
 */
export const handleError: HandleClientError = ({ kind, error }) => {
	if (kind !== 'unknown') return;
	if (error instanceof ApiError && [403, 404].includes(error.status))
		return { status: error.status, message: error.message };
	console.error(error);
};
