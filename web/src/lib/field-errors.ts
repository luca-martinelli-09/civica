import { ApiError, UserError, translateErrorCode } from '#lib/api.js';
import { m } from '#lib/paraglide/messages.js';

/**
 * Gli errori per campo di un input non valido (`error.fields` dell'API) sotto i controlli del
 * modulo: il controllo si trova per `name`, per `id` o per un `id` che finisce col nome del campo
 * (`season-code` per `code`). Segna `aria-invalid`, collega il testo con `aria-describedby` e mette
 * il focus sul primo. Restituisce il testo del riepilogo in cima, con i campi non trovati.
 */
export function formError(e: unknown, form: HTMLFormElement): string {
	clearFieldErrors(form);
	if (!(e instanceof ApiError)) return e instanceof UserError ? e.message : m.error_internal();
	if (!e.fields) return e.detail ? `${e.message} ${e.detail}` : e.message;

	const { marked, unmatched } = markFields(
		form,
		Object.entries(e.fields).map(([field, code]) => [field, translateErrorCode(code)])
	);
	marked[0]?.focus();
	// un errore del dominio senza il suo campo nel modulo resta un messaggio in cima, com'era
	if (marked.length === 0) return unmatched.join(' ');
	return [m.error_fields_summary(), ...unmatched].join(' ');
}

/**
 * Mette sotto i controlli di `root` i testi `[campo, testo]` (il campo come in `formError`, anche
 * l'`id` del controllo), senza toccare il focus: i controlli segnati nell'ordine della pagina e i
 * testi che non hanno trovato il loro controllo. Non toglie gli errori di prima
 * (`clearFieldErrors`).
 */
export function markFields(root: HTMLElement, errors: [string, string][]) {
	const marked: HTMLElement[] = [];
	const unmatched: string[] = [];
	for (const [field, text] of errors) {
		const control = findControl(root, field);
		if (!control) {
			unmatched.push(text);
			continue;
		}
		const note = document.createElement('p');
		note.id = `${control.id || field}-errore`;
		note.dataset.fieldError = '';
		note.className = 'text-sm text-destructive';
		note.textContent = text;
		(control.closest('[data-slot=field], [data-slot=field-set]') ?? control.parentElement)?.append(
			note
		);
		control.setAttribute('aria-invalid', 'true');
		control.dataset.fieldMarked = control.getAttribute('aria-describedby') ?? '';
		control.setAttribute('aria-describedby', `${control.dataset.fieldMarked} ${note.id}`.trim());
		marked.push(control);
	}
	// il primo nell'ordine della pagina, non in quello dell'API
	marked.sort((a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1));
	return { marked, unmatched };
}

export function clearFieldErrors(form: HTMLElement) {
	form.querySelectorAll('[data-field-error]').forEach((n) => n.remove());
	form.querySelectorAll<HTMLElement>('[data-field-marked]').forEach(unmark);
}

/** Toglie l'errore di un solo controllo, trovato per `id`. */
export function clearFieldError(id: string) {
	document.getElementById(`${id}-errore`)?.remove();
	const control = document.getElementById(id);
	if (control?.dataset.fieldMarked !== undefined) unmark(control);
}

function unmark(control: HTMLElement) {
	const before = control.dataset.fieldMarked;
	if (before) control.setAttribute('aria-describedby', before);
	else control.removeAttribute('aria-describedby');
	control.removeAttribute('aria-invalid');
	delete control.dataset.fieldMarked;
}

function findControl(form: HTMLElement, field: string): HTMLElement | null {
	const name = CSS.escape(field);
	const tail = `-${field.replaceAll('_', '-')}`;
	return (
		form.querySelector<HTMLElement>(`[name="${name}"], #${name}`) ??
		[...form.querySelectorAll<HTMLElement>('[id]')].find(
			(el) => el.id.endsWith(tail) || el.id.endsWith(`-${field}`)
		) ??
		null
	);
}

/**
 * Un clic nel modulo che cambia i dati senza `input` né `change`: aggiungere o togliere una riga,
 * un interruttore, una spunta. Non contano i pulsanti che aprono un menu, una finestra o una
 * scheda, né l'invio.
 */
export function changesForm(event: MouseEvent): boolean {
	const button = (event.target as Element | null)?.closest('button');
	return (
		!!button &&
		button.type !== 'submit' &&
		!button.disabled &&
		!button.hasAttribute('aria-haspopup') &&
		!button.hasAttribute('aria-expanded') &&
		button.getAttribute('role') !== 'tab'
	);
}
