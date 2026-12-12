<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { searchParties } from '#lib/search.js';

	/** Nuova fattura elettronica (in bozza) o nuovo preventivo, oppure una bozza o un preventivo
	 * aperto da modificare: il destinatario si sceglie dall'anagrafica (persona o organizzazione). */
	let {
		open = $bindable(false),
		entities,
		editing = null,
		draft = null,
		kind: initialKind = 'invoice'
	}: {
		open?: boolean;
		entities: { id: string; name: string }[];
		/** Il preventivo aperto in modifica. */
		editing?: Schemas['BillingDocumentRow'] | null;
		/** La fattura in bozza da modificare. */
		draft?: Schemas['BillingDocumentRow'] | null;
		kind?: 'invoice' | 'estimate';
	} = $props();

	type Line = { description: string; quantity: number; euros: number | null; vat: string };
	const newLine = (): Line => ({ description: '', quantity: 1, euros: null, vat: '22' });
	// aliquote, oppure a zero la natura dell'operazione
	const vats = [
		['22', '22%'],
		['10', '10%'],
		['5', '5%'],
		['4', '4%'],
		['N4', m.invoice_vat_n4()],
		['N2.2', m.invoice_vat_n2()],
		['N1', m.invoice_vat_n1()]
	] as const;

	let kind = $state<'invoice' | 'estimate'>('invoice');
	let party = $state<ComboItem | null>(null);
	let entity = $state('');
	let lines = $state<Line[]>([newLine()]);
	let validUntil = $state('');
	let notes = $state('');

	// a ogni apertura il modulo riparte: vuoto, o dal preventivo in modifica
	$effect(() => {
		if (!open) return;
		const e = editing ?? draft;
		kind = editing ? 'estimate' : draft ? 'invoice' : initialKind;
		party = e?.party_id ? { value: e.party_id, label: e.party_name ?? '' } : null;
		entity = e?.legal_entity_id ?? entities[0]?.id ?? '';
		validUntil = editing?.valid_until ?? '';
		notes = editing?.notes ?? '';
		lines = e
			? e.lines.map((l) => ({
					description: l.description,
					quantity: l.quantity ?? 1,
					euros: l.unit_cents / 100,
					vat: l.vat_nature ?? String(l.vat_rate)
				}))
			: [newLine()];
	});

	const toLines = () =>
		lines.map((l) => ({
			description: l.description,
			quantity: l.quantity,
			unit_cents: Math.round((l.euros ?? 0) * 100),
			vat_rate: l.vat.startsWith('N') ? 0 : Number(l.vat),
			vat_nature: l.vat.startsWith('N') ? l.vat : null
		}));
	const net = $derived(
		lines.reduce((s, l) => s + Math.round((l.euros ?? 0) * 100) * (l.quantity || 0), 0)
	);

	function save() {
		if (kind === 'invoice')
			return api(draft ? `/invoice-drafts/${draft.id}` : '/invoice-drafts', {
				method: draft ? 'PUT' : 'POST',
				body: {
					legal_entity_id: entity,
					party_id: party?.value ?? null,
					lines: toLines(),
					tax_regime: draft?.tax_regime ?? null
				} satisfies Schemas['InvoiceDraftInput']
			});
		return api(editing ? `/estimates/${editing.id}` : '/estimates', {
			method: editing ? 'PUT' : 'POST',
			body: {
				legal_entity_id: entity,
				party_id: party?.value ?? null,
				lines: toLines(),
				valid_until: validUntil || null,
				notes: notes || null
			} satisfies Schemas['EstimateInput']
		});
	}
</script>

<FormDialog
	bind:open
	wide
	title={editing
		? m.estimate_editing()
		: draft
			? m.invoice_draft_editing()
			: kind === 'invoice'
				? m.invoice_new()
				: m.estimate_new()}
	description={kind === 'invoice' ? m.invoice_draft_hint() : undefined}
	submitLabel={kind === 'invoice'
		? m.invoice_draft_save()
		: editing
			? m.save()
			: m.estimate_create()}
	onsubmit={save}
>
	{#if !editing && !draft}
		<Field.Field>
			<Field.FieldLabel for="doc-kind">{m.estimate_kind()}</Field.FieldLabel>
			<Choice
				id="doc-kind"
				items={[
					{ value: 'invoice', label: m.estimate_kind_invoice() },
					{ value: 'estimate', label: m.estimate_kind_estimate() }
				]}
				bind:value={() => kind, (v) => (kind = v === 'estimate' ? 'estimate' : 'invoice')}
			/>
		</Field.Field>
	{/if}
	<Field.Field>
		<Field.FieldLabel for="doc-party">{m.docs_recipient()}</Field.FieldLabel>
		<Combobox id="doc-party" search={searchParties} bind:value={party} />
	</Field.Field>
	{#if entities.length > 1}
		<Field.Field>
			<Field.FieldLabel for="doc-entity">{m.ms_entity()}</Field.FieldLabel>
			<Choice
				id="doc-entity"
				items={entities.map((e) => ({ value: e.id, label: e.name }))}
				bind:value={entity}
			/>
		</Field.Field>
	{/if}
	<fieldset class="flex flex-col gap-3">
		<legend class="mb-2 text-sm font-medium">{m.docs_lines()}</legend>
		{#each lines as line, n (n)}
			<div class="grid grid-cols-[1fr_auto] gap-2 rounded-md border p-2">
				<Input
					aria-label={m.invoice_description()}
					placeholder={m.invoice_description()}
					required
					bind:value={line.description}
				/>
				<Button
					variant="ghost"
					size="icon"
					aria-label={m.invoice_remove_line()}
					disabled={lines.length === 1}
					onclick={() => lines.splice(n, 1)}
				>
					<XIcon />
				</Button>
				<div class="col-span-2 grid grid-cols-3 gap-2">
					<NumberField
						class="w-full"
						min={1}
						aria-label={m.invoice_quantity()}
						required
						bind:value={line.quantity}
					/>
					<Input
						type="number"
						min="0.01"
						step="0.01"
						aria-label={m.invoice_price()}
						placeholder={m.invoice_price()}
						required
						bind:value={line.euros}
					/>
					<Choice
						aria-label={m.invoice_vat()}
						items={vats.map(([code, label]) => ({ value: code, label }))}
						bind:value={line.vat}
					/>
				</div>
			</div>
		{/each}
		<div class="flex items-center justify-between gap-2">
			<Button variant="ghost" size="sm" onclick={() => lines.push(newLine())}>
				<PlusIcon data-icon="inline-start" />
				{m.invoice_add_line()}
			</Button>
			<span class="text-sm text-muted-foreground tabular-nums"
				>{m.docs_net({ amount: money(net) })}</span
			>
		</div>
	</fieldset>
	{#if kind === 'estimate'}
		<Field.Field>
			<Field.FieldLabel for="estimate-until">{m.estimate_valid_until()}</Field.FieldLabel>
			<DatePicker id="estimate-until" bind:value={validUntil} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="estimate-notes">{m.estimate_notes()}</Field.FieldLabel>
			<Textarea id="estimate-notes" rows={2} bind:value={notes} />
		</Field.Field>
	{/if}
</FormDialog>
