<script lang="ts">
	import { changesForm, clearFieldErrors, formError } from '#lib/field-errors.js';
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import UnsavedGuard from '#lib/components/app/unsaved-guard.svelte';
	import { toast } from '#lib/toast.svelte.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormActions from '#lib/components/app/form-actions.svelte';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import type { Crumb } from '#lib/components/app/crumbs.svelte';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Modulo su una pagina sua, uguale ovunque: centrato e largo al massimo 920px, percorso e
	 * titolo in testa, sezioni in card (`FormSection`) e la barra Annulla/Salva fissa in fondo.
	 * Errori tradotti, attesa, e salvato torna a `doneHref`, se c'è (altrimenti ci pensa `onsubmit`).
	 */
	let {
		submitLabel = m.save(),
		doneMessage = m.saved(),
		cancelHref,
		doneHref,
		onsubmit,
		title,
		description,
		crumbs,
		current,
		header,
		extra,
		children
	}: {
		submitLabel?: string;
		/** Conferma mostrata a cosa fatta, con lo stesso verbo del pulsante. */
		doneMessage?: string;
		cancelHref: string;
		doneHref?: string;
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
		children: Snippet;
	} = $props();

	let pending = $state(false);
	let error = $state<string | null>(null);
	// modifiche non salvate: uscendo dalla pagina si chiede prima
	let dirty = $state(false);
	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const form = event.currentTarget as HTMLFormElement;
		clearFieldErrors(form);
		pending = true;
		error = null;
		// onsubmit può già cambiare pagina: le modifiche si danno per salvate, e tornano in sospeso se fallisce
		const was = dirty;
		dirty = false;
		try {
			await onsubmit();
			toast(doneMessage);
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- doneHref arriva da resolve()
			if (doneHref) await goto(doneHref, { invalidateAll: true });
		} catch (e) {
			dirty = was;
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
		oninput={() => (dirty = true)}
		onchange={() => (dirty = true)}
		onclick={(e) => changesForm(e) && (dirty = true)}
	>
		{#if error}<ErrorAlert message={error} />{/if}
		{@render children()}
		<FormActions {pending} {submitLabel} {cancelHref} {extra} />
	</form>
{/snippet}

{#if title}
	<FormLayout {title} {description} {crumbs} {current} {header}>{@render form()}</FormLayout>
{:else}
	<div class="mx-auto flex w-full max-w-230 flex-col gap-6">{@render form()}</div>
{/if}

<UnsavedGuard bind:dirty />
