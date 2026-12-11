<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Nota di credito elettronica (TD04) di una fattura emessa: tutto il residuo, un importo
	 * (IVA compresa) o alcune righe della fattura. */
	let { invoice = $bindable() }: { invoice: Schemas['BillingDocumentRow'] | null } = $props();

	let reason = $state('');
	let mode = $state<'all' | 'amount' | 'lines'>('all');
	let euros = $state<number | null>(null);
	let picked = $state<boolean[]>([]);
	// l'ultima fattura scelta resta mostrata mentre la finestra si chiude
	let last = $state<Schemas['BillingDocumentRow'] | null>(null);
	$effect(() => {
		if (!invoice) return;
		last = invoice;
		reason = '';
		mode = 'all';
		euros = null;
		picked = invoice.lines.map(() => false);
	});
	const left = $derived(last ? last.total_cents - last.credited_cents : 0);

	function submit() {
		const body: Schemas['CreditNoteInput'] = { reason };
		if (mode === 'amount') body.amount_cents = Math.round((euros ?? 0) * 100);
		if (mode === 'lines') body.lines = last!.lines.filter((_, n) => picked[n]);
		return api(`/fiscal-documents/${last!.id}/credit-note`, { method: 'POST', body });
	}
</script>

<FormDialog
	bind:open={() => invoice !== null, (o) => !o && (invoice = null)}
	title={m.invoice_credit_note_title({ number: last?.number ?? '' })}
	description={m.invoice_credit_note_hint({ left: money(left) })}
	submitLabel={m.credit_note_action()}
	doneMessage={m.invoice_credit_note_done()}
	destructive
	onsubmit={submit}
>
	<Field.Field>
		<Field.FieldLabel for="note-reason">{m.enrollments_reason()}</Field.FieldLabel>
		<Input id="note-reason" required maxlength={200} bind:value={reason} />
	</Field.Field>
	<Field.Field>
		<Field.FieldLabel for="note-mode">{m.invoice_credit_note_what()}</Field.FieldLabel>
		<Choice
			id="note-mode"
			items={[
				{ value: 'all', label: m.invoice_credit_note_all({ left: money(left) }) },
				{ value: 'amount', label: m.invoice_credit_note_amount() },
				{ value: 'lines', label: m.invoice_credit_note_lines() }
			]}
			bind:value={() => mode, (v) => (mode = v === 'amount' || v === 'lines' ? v : 'all')}
		/>
	</Field.Field>
	{#if mode === 'amount'}
		<Field.Field>
			<Field.FieldLabel for="note-amount">{m.credit_note_amount()}</Field.FieldLabel>
			<Input
				id="note-amount"
				type="number"
				min="0.01"
				step="0.01"
				max={left / 100}
				required
				bind:value={euros}
			/>
			<Field.FieldDescription>{m.invoice_credit_note_amount_hint()}</Field.FieldDescription>
		</Field.Field>
	{:else if mode === 'lines' && last}
		<fieldset class="flex flex-col gap-2">
			<legend class="mb-2 text-sm font-medium">{m.docs_lines()}</legend>
			{#each last.lines as line, n (n)}
				<Field.Field orientation="horizontal">
					<Checkbox id="note-line-{n}" bind:checked={picked[n]} />
					<Field.FieldLabel for="note-line-{n}" class="font-normal">
						{line.description} · {line.quantity ?? 1} × {money(line.unit_cents)} ·
						{line.vat_nature ?? `${line.vat_rate}%`}
					</Field.FieldLabel>
				</Field.Field>
			{/each}
		</fieldset>
	{/if}
</FormDialog>
