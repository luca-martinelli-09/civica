<script lang="ts" module>
	export type Kind = 'refund' | 'reissue' | 'reverse' | 'void' | 'delete';
</script>

<script lang="ts">
	import { reload } from '#lib/reload.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';
	import { toast } from '#lib/toast.svelte.js';

	/**
	 * Le correzioni di un incasso, uguali dalla scheda, dalla prima nota e dal dettaglio del
	 * movimento: ricevuta, rimborso, riemissione, nota di credito, annullo, eliminazione. Le finestre sono qui una
	 * volta sola; i menu delle righe le aprono con `start`.
	 */
	type P = Schemas['PersonPayment'];

	let current = $state<P | null>(null);
	let open = $state<Kind | null>(null);
	let reason = $state('');
	let euros = $state<number | null>(null);
	let refundMethod = $state('credit');

	export function start(kind: Kind, p: P) {
		current = p;
		reason = kind === 'reissue' ? m.reissue_reason_default() : '';
		euros = kind === 'refund' ? p.available_cents / 100 : null;
		refundMethod = 'credit';
		open = kind;
	}

	// l'errore della ricevuta (un'azione a un clic, senza finestra) resta dove il componente è montato
	let receiptError = $state<string | null>(null);
	export async function issueReceipt(p: P) {
		receiptError = null;
		try {
			await api(`/payments/${p.id}/receipt`, { method: 'POST' });
			toast(m.done());
			await reload();
		} catch (e) {
			receiptError = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	const is = (k: Kind) => () => open === k;
	const close = (k: Kind) => (v: boolean) => {
		if (!v && open === k) open = null;
	};

	const refund = () =>
		api(`/payments/${current!.id}/refund`, {
			method: 'POST',
			body: {
				amount_cents: toCents(euros),
				method: refundMethod,
				reason
			} satisfies Schemas['RefundInput']
		});
	const reissue = () =>
		api(`/fiscal-documents/${current!.receipt_id}/reissues`, {
			method: 'POST',
			body: { reason } satisfies Schemas['ReissueInput']
		});
	const reverse = () =>
		api(`/fiscal-documents/${current!.receipt_id}/credit-note`, {
			method: 'POST',
			body: {
				reason,
				amount_cents: euros ? toCents(euros) : null
			} satisfies Schemas['CreditNoteInput']
		});
	const voidPayment = () =>
		api<Schemas['Voided']>(`/payments/${current!.id}/void`, {
			method: 'POST',
			body: { reason } satisfies Schemas['VoidInput']
		}).then((v) => v.warning && toast(m.void_done({ warning: v.warning })));
</script>

{#if receiptError}<ErrorAlert message={receiptError} />{/if}

<FormDialog
	bind:open={is('void'), close('void')}
	title={current ? m.void_title({ amount: money(current.amount_cents) }) : ''}
	submitLabel={m.void_action()}
	destructive
	onsubmit={voidPayment}
>
	<Field.Field>
		<Field.FieldLabel for="void-reason">{m.enrollments_reason()}</Field.FieldLabel>
		<Input id="void-reason" required bind:value={reason} />
		<Field.FieldDescription>{m.void_hint()}</Field.FieldDescription>
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={is('delete'), close('delete')}
	title={current ? m.payment_delete_title({ amount: money(current.amount_cents) }) : ''}
	description={m.payment_delete_hint()}
	submitLabel={m.payment_delete()}
	destructive
	onsubmit={() => api(`/payments/${current!.id}`, { method: 'DELETE' })}
/>

<FormDialog bind:open={is('refund'), close('refund')} title={m.refund_title()} onsubmit={refund}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="refund-amount">{m.prices_amount()}</Field.FieldLabel>
				<Input
					id="refund-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={euros}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="refund-method">{m.payments_method()}</Field.FieldLabel>
				<Choice
					id="refund-method"
					items={[
						{ value: 'credit', label: m.refund_to_credit() },
						...(current?.method !== 'credit'
							? [
									{ value: 'bank_transfer', label: m.payment_method_bank_transfer() },
									{ value: 'cash', label: m.payment_method_cash() }
								]
							: [])
					]}
					bind:value={refundMethod}
				/>
				{#if refundMethod !== 'credit' && current?.receipt_id}
					<Field.FieldDescription>{m.refund_credit_note_hint()}</Field.FieldDescription>
				{/if}
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="refund-reason">{m.enrollments_reason()}</Field.FieldLabel>
			<Input id="refund-reason" required bind:value={reason} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={is('reverse'), close('reverse')}
	title={current ? m.credit_note_title({ number: current.receipt_number ?? '' }) : ''}
	submitLabel={m.credit_note_action()}
	destructive
	onsubmit={reverse}
>
	<Field.Field>
		<Field.FieldLabel for="reverse-reason">{m.enrollments_reason()}</Field.FieldLabel>
		<Input id="reverse-reason" required bind:value={reason} />
	</Field.Field>
	<Field.Field>
		<Field.FieldLabel for="reverse-amount">{m.credit_note_amount()}</Field.FieldLabel>
		<Input
			id="reverse-amount"
			type="number"
			min="0.01"
			step="0.01"
			max={current ? (current.amount_cents - current.reversed_cents) / 100 : undefined}
			placeholder={current ? money(current.amount_cents - current.reversed_cents) : ''}
			bind:value={euros}
		/>
		<Field.FieldDescription>{m.credit_note_hint()}</Field.FieldDescription>
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={is('reissue'), close('reissue')}
	title={current ? m.reissue_title({ number: current.receipt_number ?? '' }) : ''}
	description={m.reissue_hint()}
	submitLabel={m.reissue_action()}
	onsubmit={reissue}
>
	<Field.Field>
		<Field.FieldLabel for="reissue-reason">{m.enrollments_reason()}</Field.FieldLabel>
		<Input id="reissue-reason" required bind:value={reason} />
	</Field.Field>
</FormDialog>
