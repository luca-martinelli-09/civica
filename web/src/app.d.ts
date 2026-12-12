// See https://svelte.dev/docs/kit/types#app.d.ts
// for information about these interfaces
declare global {
	namespace App {
		// interface Error {}
		// interface Locals {}
		// interface PageData {}
		interface PageState {
			/** Il passo della prenotazione da cui si è arrivati (`booking-steps.svelte`). */
			bookingFrom?: string;
			/** Il passo mostrato, scelto con pushState/replaceState (page.url non cambia). */
			bookingStep?: string;
		}
		// interface Platform {}
	}
}

export {};
