/** Conferme brevi dopo un'azione riuscita, lette anche dai lettori di schermo. */
export type ToastAction = { label: string; run: () => void };
export const toasts = $state<{ id: number; text: string; action?: ToastAction }[]>([]);

let next = 0;

const drop = (id: number) => {
	const i = toasts.findIndex((t) => t.id === id);
	if (i >= 0) toasts.splice(i, 1);
};

/** Con `action` (es. «Annulla») resta di più, il tempo di cambiare idea. */
export function toast(text: string, action?: ToastAction) {
	const id = ++next;
	toasts.push({
		id,
		text,
		action: action && {
			label: action.label,
			run: () => {
				drop(id);
				action.run();
			}
		}
	});
	setTimeout(() => drop(id), action ? 8000 : 4000);
}
