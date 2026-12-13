/** La ricerca globale aperta o chiusa: la apre il menu, la barra in alto del telefono o Ctrl+K. */
export const searchDialog = $state({ open: false });

/** La scorciatoia come la scrive il sistema: ⌘K su Mac, iPhone e iPad, Ctrl K altrove. */
export const searchShortcut = () =>
	typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘K' : 'Ctrl K';
