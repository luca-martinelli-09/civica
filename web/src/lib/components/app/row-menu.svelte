<script lang="ts" module>
	/** Una voce del menu ⋯ di una riga: un collegamento o un'azione. */
	export type RowAction = {
		label: string;
		href?: string;
		/** Il collegamento scarica un file invece di aprire una pagina. */
		download?: boolean;
		onselect?: () => unknown;
		disabled?: boolean;
	};
</script>

<script lang="ts">
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Il menu ⋯ in fondo alla riga di una tabella, uguale ovunque: le azioni, poi l'eliminazione in
	 * rosso, sempre con la finestra di conferma.
	 */
	let {
		name,
		actions = [],
		remove
	}: {
		/** Il nome della riga, per il pulsante e la conferma. */
		name: string;
		actions?: RowAction[];
		/** L'eliminazione: chiede conferma, poi chiama `run` e ricarica la pagina. */
		remove?: { run: () => Promise<unknown>; hint?: string; label?: string };
	} = $props();

	let confirming = $state(false);
</script>

<!-- un menu senza voci non si mostra -->
{#if actions.length || remove}
	<DropdownMenu.Root>
		<DropdownMenu.Trigger>
			{#snippet child({ props })}
				<Button {...props} variant="ghost" size="icon-sm" aria-label={m.pay_actions({ name })}>
					<EllipsisIcon />
				</Button>
			{/snippet}
		</DropdownMenu.Trigger>
		<DropdownMenu.Content align="end">
			{#each actions as a (a.label)}
				{#if a.href}
					<DropdownMenu.Item disabled={a.disabled}>
						{#snippet child({ props })}
							<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- chi chiama passa un indirizzo da resolve() -->
							<a {...props} href={a.href} download={a.download}>{a.label}</a>
						{/snippet}
					</DropdownMenu.Item>
				{:else}
					<DropdownMenu.Item disabled={a.disabled} onSelect={() => a.onselect?.()}
						>{a.label}</DropdownMenu.Item
					>
				{/if}
			{/each}
			{#if remove}
				{#if actions.length}<DropdownMenu.Separator />{/if}
				<DropdownMenu.Item variant="destructive" onSelect={() => (confirming = true)}
					>{remove.label ?? m.delete()}</DropdownMenu.Item
				>
			{/if}
		</DropdownMenu.Content>
	</DropdownMenu.Root>
{/if}

{#if remove}
	<FormDialog
		bind:open={confirming}
		destructive
		title={m.row_delete_title({ name })}
		description={remove.hint ?? m.row_delete_hint()}
		submitLabel={remove.label ?? m.delete()}
		onsubmit={remove.run}
	/>
{/if}
