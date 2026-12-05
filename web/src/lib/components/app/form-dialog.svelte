<script lang="ts">
	import type { Snippet } from 'svelte';
	import { invalidateAll } from '$app/navigation';
	import { ApiError, UserError } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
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
		cancelLabel = m.cancel(),
		destructive = false,
		wide = false,
		onsubmit,
		children
	}: {
		open?: boolean;
		title: string;
		description?: string;
		submitLabel?: string;
		cancelLabel?: string;
		/** Conferma di un'azione che toglie qualcosa: pulsante rosso. */
		destructive?: boolean;
		/** Finestra larga, per un modulo con l'anteprima accanto. */
		wide?: boolean;
		onsubmit: () => Promise<unknown>;
		children?: Snippet;
	} = $props();

	let pending = $state(false);
	let error = $state<string | null>(null);

	$effect(() => {
		if (open) error = null;
	});

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		pending = true;
		error = null;
		try {
			await onsubmit();
			open = false;
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError && e.detail
					? `${e.message} ${e.detail}`
					: e instanceof ApiError || e instanceof UserError
						? e.message
						: m.error_internal();
		} finally {
			pending = false;
		}
	}
</script>

<Dialog.Root bind:open>
	<Dialog.Content class={cn('max-h-[90svh] overflow-y-auto sm:max-w-lg', wide && 'lg:max-w-5xl')}>
		<form class="flex flex-col gap-4" onsubmit={submit}>
			<Dialog.Header>
				<Dialog.Title>{title}</Dialog.Title>
				{#if description}<Dialog.Description>{description}</Dialog.Description>{/if}
			</Dialog.Header>
			{#if error}<ErrorAlert message={error} />{/if}
			{@render children?.()}
			<Dialog.Footer>
				<Button variant="ghost" onclick={() => (open = false)}>{cancelLabel}</Button>
				<Button type="submit" variant={destructive ? 'destructive' : 'default'} disabled={pending}>
					{#if pending}<Spinner data-icon="inline-start" />{/if}
					{submitLabel}
				</Button>
			</Dialog.Footer>
		</form>
	</Dialog.Content>
</Dialog.Root>
