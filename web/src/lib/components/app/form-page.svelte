<script lang="ts">
	import { changesForm, clearFieldErrors, formError } from '#lib/field-errors.js';
	import { onMount, tick, type Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { reload } from '#lib/reload.js';
	import { page } from '$app/state';
	import UnsavedGuard from '#lib/components/app/unsaved-guard.svelte';
	import { toast } from '#lib/toast.svelte.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormActions from '#lib/components/app/form-actions.svelte';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import type { Crumb } from '#lib/components/app/crumbs.svelte';
	import { changed, snapshot } from '#lib/dirty.js';
	import { redrawForm } from '#lib/form-view.svelte.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Modulo su una pagina sua, uguale ovunque: centrato e largo al massimo 920px, percorso e
	 * titolo in testa, sezioni in card (`FormSection`) e la barra Annulla/Salva fissa in fondo.
	 * Errori tradotti, attesa, toast, e la guardia delle modifiche non salvate.
	 *
	 * Modifica (senza `cancelHref`): salvato si resta sulla pagina, ridisegnata dai dati ricaricati;
	 * Annulla torna all'ultima versione salvata; senza modifiche i due pulsanti sono spenti.
	 * Creazione (con `cancelHref`): Annulla torna lì; `onsubmit` va alla pagina del nuovo oggetto
	 * (`replaceState`, perché Indietro non riporti al modulo vuoto) oppure, se non ne ha una, ci
	 * pensa `doneHref`.
	 */
	let {
		submitLabel = m.save(),
		doneMessage = m.saved(),
		cancelHref,
		doneHref,
		value,
		redraw = true,
		onsubmit,
		title,
		description,
		crumbs,
		current,
		header,
		extra,
		full = false,
		cancel = true,
		children
	}: {
		submitLabel?: string;
		/** Conferma mostrata a cosa fatta, con lo stesso verbo del pulsante. */
		doneMessage?: string;
		/** Solo nella creazione: dove porta Annulla. */
		cancelHref?: string;
		/** Solo nella creazione di un oggetto senza una pagina sua: dove andare dopo. */
		doneHref?: string;
		/** Lo stato del modulo, per sapere se ci sono modifiche (`lib/dirty.ts`). */
		value?: unknown;
		/**
		 * Salvato, la pagina si ridisegna dai dati ricaricati. `false` per una pagina che dopo il
		 * salvataggio ha ancora qualcosa da mostrare (un dialogo): si ricaricano solo i dati.
		 */
		redraw?: boolean;
		onsubmit: () => Promise<unknown>;
		/** Testata: titolo e percorso (gli antenati; la pagina corrente è `current` o il titolo). */
		title?: string;
		description?: string;
		crumbs?: Crumb[];
		current?: string;
		/** Azioni a destra del titolo. */
		header?: Snippet;
		/** Azioni secondarie nella barra in fondo, a sinistra (es. Elimina). */
		extra?: Snippet;
		/** Senza titolo, dentro una pagina a tutta larghezza (es. una scheda): niente colonna stretta. */
		full?: boolean;
		/** `false`: niente Annulla, e Salva attivo anche senza modifiche (una conferma). */
		cancel?: boolean;
		children: Snippet;
	} = $props();

	let pending = $state(false);
	let leaving = $state(false);
	let error = $state<string | null>(null);
	// la fotografia dei valori salvati, presa dopo che la pagina ha sistemato il suo stato
	let saved = $state<string | null>(null);
	// senza `value` contano i tasti e i clic dentro il modulo
	let touched = $state(false);
	let alive = true;
	onMount(() => {
		tick().then(() => (saved = snapshot(value)));
		return () => (alive = false);
	});
	const dirty = $derived(value === undefined ? touched : changed(saved, value));
	const editing = $derived(!cancelHref);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const form = event.currentTarget as HTMLFormElement;
		clearFieldErrors(form);
		pending = true;
		error = null;
		const from = page.url.href;
		try {
			// onsubmit può già cambiare pagina: intanto la guardia tace (`pending`)
			await onsubmit();
			toast(doneMessage);
			// se onsubmit ha già cambiato pagina (o la mostra diversa), il modulo non c'è più
			await tick();
			if (!alive) return;
			leaving = true;
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- doneHref arriva da resolve()
			if (doneHref) return await goto(doneHref, { invalidateAll: true });
			// restando sulla pagina (o passando dal modulo nuovo a quello dell'oggetto) si riparte dal salvato
			if (page.url.href === from) {
				await reload();
				if (!redraw) {
					saved = snapshot(value);
					leaving = false;
					return;
				}
			}
			redrawForm();
		} catch (e) {
			leaving = false;
			error = formError(e, form);
		} finally {
			pending = false;
		}
	}
</script>

{#snippet form()}
	<!-- i clic dei pulsanti interni, anche da tastiera, segnano le modifiche -->
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
	<form
		class="flex flex-col gap-6"
		onsubmit={submit}
		oninput={() => (touched = true)}
		onchange={() => (touched = true)}
		onclick={(e) => changesForm(e) && (touched = true)}
	>
		{#if error}<ErrorAlert message={error} />{/if}
		{@render children()}
		<FormActions
			{pending}
			{submitLabel}
			{cancelHref}
			{extra}
			{full}
			clean={cancel && editing && value !== undefined && !dirty}
			oncancel={cancel ? () => (editing ? redrawForm() : (leaving = true)) : undefined}
		/>
	</form>
{/snippet}

{#if title}
	<FormLayout {title} {description} {crumbs} {current} {header}>{@render form()}</FormLayout>
{:else}
	<div class={['mx-auto flex w-full flex-col gap-6', !full && 'max-w-230']}>{@render form()}</div>
{/if}

<UnsavedGuard dirty={dirty && !pending && !leaving} />
