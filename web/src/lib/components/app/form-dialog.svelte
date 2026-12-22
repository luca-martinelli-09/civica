<script lang="ts">
	import { clearFieldErrors, formError } from '#lib/field-errors.js';
	import { tick, type Snippet } from 'svelte';
	import { reload } from '#lib/reload.js';
	import LeaveGuard from '#lib/components/app/leave-guard.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { toast } from '#lib/toast.svelte.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';

	/**
	 * Finestra con un modulo che salva sull'API: errori tradotti, attesa, e alla fine chiude e
	 * ricarica i dati della pagina.
	 */
	let {
		open = $bindable(false),
		title,
		description,
		submitLabel = m.save(),
		doneMessage,
		cancelLabel = m.cancel(),
		destructive = false,
		wide = false,
		disabled = false,
		onsubmit,
		children
	}: {
		open?: boolean;
		title: string;
		description?: string;
		submitLabel?: string;
		/** Conferma a cosa fatta; di serie «Salvato» per i moduli e «Fatto» per le conferme, vuota nessuna. */
		doneMessage?: string;
		cancelLabel?: string;
		/** Conferma di un'azione che toglie qualcosa: pulsante rosso. */
		destructive?: boolean;
		/** Finestra larga, per un modulo con l'anteprima accanto. */
		wide?: boolean;
		/** Non c'è ancora niente da confermare. */
		disabled?: boolean;
		onsubmit: () => Promise<unknown>;
		children?: Snippet;
	} = $props();

	let pending = $state(false);
	let error = $state<string | null>(null);

	// modifiche non salvate: chiudendo con Esc o fuori dalla finestra si chiede prima
	let dirty = $state(false);
	let asking = $state(false);
	$effect(() => {
		if (open) {
			error = null;
			dirty = false;
		}
	});
	function guard(event: Event) {
		if (!dirty) return;
		event.preventDefault();
		asking = true;
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const form = event.currentTarget as HTMLFormElement;
		clearFieldErrors(form);
		pending = true;
		error = null;
		try {
			await onsubmit();
			dirty = false;
			open = false;
			const done = doneMessage ?? (destructive ? m.done() : m.saved());
			if (done) toast(done);
			await reload();
		} catch (e) {
			error = formError(e, form);
			await tick();
			// in un modulo lungo l'errore in cima resterebbe fuori vista
			form.querySelector('[role=alert]')?.scrollIntoView({ block: 'center' });
		} finally {
			pending = false;
		}
	}
</script>

<Dialog.Root bind:open>
	<Dialog.Content
		class={cn('max-h-[90svh] overflow-y-auto sm:max-w-lg', wide && 'lg:max-w-5xl')}
		onEscapeKeydown={guard}
		onInteractOutside={guard}
	>
		<form
			class="flex flex-col gap-4"
			onsubmit={submit}
			oninput={() => (dirty = true)}
			onchange={() => (dirty = true)}
		>
			<Dialog.Header>
				<Dialog.Title>{title}</Dialog.Title>
				{#if description}<Dialog.Description>{description}</Dialog.Description>{/if}
			</Dialog.Header>
			{#if error}<ErrorAlert message={error} />{/if}
			{@render children?.()}
			<Dialog.Footer>
				<Button variant="ghost" onclick={() => (open = false)}>{cancelLabel}</Button>
				<Button
					type="submit"
					variant={destructive ? 'destructive' : 'default'}
					disabled={pending || disabled}
				>
					{#if pending}<Spinner data-icon="inline-start" />{/if}
					{pending ? m.saving() : submitLabel}
				</Button>
			</Dialog.Footer>
		</form>
	</Dialog.Content>
</Dialog.Root>

<LeaveGuard bind:open={asking} onleave={() => ((dirty = false), (open = false))} />
