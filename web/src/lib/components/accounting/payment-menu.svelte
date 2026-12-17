<script lang="ts">
	import type { Snippet } from 'svelte';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import type { Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import BlockedItem from '#lib/components/app/blocked-item.svelte';
	import type PaymentActions from './payment-actions.svelte';

	/** Il menu ⋯ di un incasso: le stesse voci nella scheda, in prima nota e nel dettaglio. */
	let {
		payment: p,
		actions,
		label,
		removable = false,
		children
	}: {
		payment: Schemas['PersonPayment'];
		actions: PaymentActions;
		/** Il nome della riga, per il pulsante. */
		label: string;
		/** Anche l'eliminazione definitiva: solo nella pagina degli incassi. */
		removable?: boolean;
		/** Voci in più in cima (apri il dettaglio, la scheda, assegna il conto). */
		children?: Snippet;
	} = $props();

	// un incasso arrivato e non annullato: le azioni che qui non si possono fare restano, spente
	const live = $derived(p.status === 'succeeded' && !p.void_reason);
	const canReissue = $derived(!!p.receipt_id && p.reversed_cents === 0);
	const canReverse = $derived(!!p.receipt_id && p.reversed_cents < p.amount_cents);
	// le voci sopra il separatore (ricevuta, nota di credito, rimborso, riemissione)
	const top = $derived(
		!!p.receipt_id || (live && p.method !== 'credit') || !!p.credit_note_id || p.available_cents > 0
	);
	// un menu senza voci non si mostra (es. incasso annullato o online in attesa)
	const any = $derived(
		!!children ||
			removable ||
			!!p.receipt_id ||
			!!p.credit_note_id ||
			p.available_cents > 0 ||
			p.can_void ||
			live
	);
</script>

{#if any}
	<DropdownMenu.Root>
		<DropdownMenu.Trigger>
			{#snippet child({ props })}
				<Button
					{...props}
					variant="ghost"
					size="icon-sm"
					aria-label={m.pay_actions({ name: label })}
				>
					<EllipsisIcon />
				</Button>
			{/snippet}
		</DropdownMenu.Trigger>
		<DropdownMenu.Content align="end">
			{#if children}
				{@render children()}
				<DropdownMenu.Separator />
			{/if}
			{#if p.receipt_id}
				<DropdownMenu.Item>
					{#snippet child({ props })}
						<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- PDF dell'API -->
						<a {...props} href="/api/fiscal-documents/{p.receipt_id}/pdf" download>
							<FileDownIcon />{m.pay_receipt_download({ number: p.receipt_number ?? '' })}
						</a>
					{/snippet}
				</DropdownMenu.Item>
			{:else if live && p.method !== 'credit'}
				<DropdownMenu.Item onSelect={() => actions.issueReceipt(p)}
					>{m.receipts_issue()}</DropdownMenu.Item
				>
			{/if}
			{#if p.credit_note_id}
				<DropdownMenu.Item>
					{#snippet child({ props })}
						<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- PDF dell'API -->
						<a {...props} href="/api/fiscal-documents/{p.credit_note_id}/pdf" download>
							<FileDownIcon />{m.credit_note_number({ number: p.credit_note_number ?? '' })}
						</a>
					{/snippet}
				</DropdownMenu.Item>
			{/if}
			{#if p.available_cents > 0}
				<DropdownMenu.Item onSelect={() => actions.start('refund', p)}>
					{m.refund_action({ amount: money(p.available_cents) })}
				</DropdownMenu.Item>
			{/if}
			{#if canReissue}
				<DropdownMenu.Item onSelect={() => actions.start('reissue', p)}>
					{m.reissue_action()}
				</DropdownMenu.Item>
			{:else if live && p.receipt_id}
				<BlockedItem label={m.reissue_action()} reason={m.reissue_blocked()} />
			{/if}
			{#if top && (live || canReverse || p.can_void)}
				<DropdownMenu.Separator />
			{/if}
			{#if canReverse}
				<DropdownMenu.Item variant="destructive" onSelect={() => actions.start('reverse', p)}>
					{m.credit_note_action()}
				</DropdownMenu.Item>
			{:else if live && !p.receipt_id}
				<BlockedItem label={m.credit_note_action()} reason={m.reverse_blocked_no_receipt()} />
			{/if}
			{#if p.can_void}
				<DropdownMenu.Item variant="destructive" onSelect={() => actions.start('void', p)}>
					{m.void_action()}
				</DropdownMenu.Item>
			{:else if live}
				<BlockedItem label={m.void_action()} reason={m.money_void_blocked()} />
			{/if}
			{#if removable}
				{#if p.can_delete}
					<DropdownMenu.Item variant="destructive" onSelect={() => actions.start('delete', p)}>
						{m.payment_delete()}
					</DropdownMenu.Item>
				{:else}
					<BlockedItem label={m.payment_delete()} reason={m.payment_delete_blocked()} />
				{/if}
			{/if}
		</DropdownMenu.Content>
	</DropdownMenu.Root>
{/if}
