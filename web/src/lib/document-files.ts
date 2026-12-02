import { apiRaw, UserError } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';

/** File dei documenti della persona: PDF e immagini fino a 10 MB (il server ricontrolla i byte). */
export const MAX_FILE = 10 * 1024 * 1024;
export const ACCEPT = 'application/pdf,image/jpeg,image/png,image/webp,image/heic,.heic';

/** Carica un file all'indirizzo dato: il documento della persona (PUT, uno solo) o un bene (POST). */
export async function uploadFile(path: string, file: File, method = 'PUT'): Promise<void> {
	if (file.size > MAX_FILE) throw new UserError(m.docs_file_too_big());
	await apiRaw(`${path}?${new URLSearchParams({ name: file.name })}`, { method, body: file });
}
