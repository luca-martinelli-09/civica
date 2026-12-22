<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import { today } from '#lib/format.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import { searchParties } from '#lib/search.js';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import MovementImpact from '#lib/components/accounting/movement-impact.svelte';
	import type { PageProps } from './$types';

	/** Spesa con giustificativo, su una pagina sua. */
	let { data }: PageProps = $props();

	const active = $derived(data.accounts.accounts.filter((a) => a.active));
	const openCenters = $derived(data.centers.filter((c) => !c.closed_on));
	// svelte-ignore state_referenced_locally
	const editing = data.editing;
	// svelte-ignore state_referenced_locally
	let expense = $state(
		editing
			? {
					account: editing.movement.cash_account_id ?? '',
					supplier: editing.expense.supplier ?? '',
					party: editing.expense.party_id
						? { value: editing.expense.party_id, label: editing.movement.counterpart ?? '' }
						: null,
					description: editing.movement.description,
					euros: -editing.movement.amount_cents / 100,
					on: editing.movement.day,
					center: editing.movement.cost_center_id ?? '',
					tag: editing.movement.tag_ids[0] ?? ''
				}
			: {
					account: active.find((a) => a.kind === 'bank')?.id ?? active[0]?.id ?? '',
					supplier: '',
					party: null as ComboItem | null,
					description: '',
					euros: 0,
					on: today(),
					center: '',
					tag: ''
				}
	);
	// i tag oltre al primo restano come sono
	const otherTags = editing?.movement.tag_ids.slice(1) ?? [];
	const back = $derived(
		editing
			? resolve('/(app)/contabilita/movimento/[source]/[id]', {
					source: 'expense',
					id: editing.expense.id
				})
			: resolve('/(app)/contabilita')
	);
	let file = $state<FileList | undefined>();
	async function saveExpense() {
		const id = editing?.expense.id;
		const saved = await api<Schemas['Saved'] | undefined>(id ? `/expenses/${id}` : '/expenses', {
			method: id ? 'PUT' : 'POST',
			body: {
				cash_account_id: expense.account,
				party_id: expense.party?.value ?? null,
				supplier: expense.supplier || null,
				description: expense.description,
				amount_cents: toCents(expense.euros),
				paid_on: expense.on,
				cost_center_id: expense.center || null,
				tag_ids: [...(expense.tag ? [expense.tag] : []), ...otherTags]
			} satisfies Schemas['ExpenseInput']
		});
		const f = file?.[0];
		if (f) {
			const res = await fetch(
				`/api/expenses/${id ?? saved?.id}/attachment?${new URLSearchParams({ name: f.name })}`,
				{
					method: 'PUT',
					headers: { 'content-type': f.type || 'application/octet-stream' },
					body: f
				}
			);
			if (!res.ok) {
				const body = await res.json().catch(() => null);
				throw new ApiError(res.status, body?.code ?? 'internal', body?.detail);
			}
		}
		// la spesa nuova apre il suo movimento, al posto del modulo vuoto
		if (!id && saved)
			await goto(
				resolve('/(app)/contabilita/movimento/[source]/[id]', { source: 'expense', id: saved.id }),
				{ replaceState: true, invalidateAll: true }
			);
	}
</script>

<svelte:head
	><title>{editing ? m.ledger_edit_expense() : m.ledger_new_expense()} · {data.site.name}</title
	></svelte:head
>

<FormPage
	title={editing ? m.ledger_edit_expense() : m.ledger_new_expense()}
	description={m.ledger_expense_hint()}
	crumbs={[
		{ label: m.ledger_title(), href: resolve('/(app)/contabilita') },
		...(editing ? [{ label: editing.movement.description, href: back }] : [])
	]}
	current={editing ? m.edit() : undefined}
	cancelHref={editing ? undefined : back}
	value={[expense, file?.[0] ?? null]}
	onsubmit={saveExpense}
>
	{#if data.impact}<MovementImpact impact={data.impact} />{/if}
	<FormSection title={m.ledger_section_expense()}>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="ex-desc">{m.ledger_description_label()}</Field.FieldLabel>
			<Input id="ex-desc" required bind:value={expense.description} />
		</Field.Field>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="ex-party">{m.ledger_supplier_party()}</Field.FieldLabel>
			<Combobox id="ex-party" search={searchParties} bind:value={expense.party} />
			<Field.FieldDescription>{m.ledger_supplier_party_help()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ex-supplier">{m.ledger_supplier()}</Field.FieldLabel>
			<Input id="ex-supplier" bind:value={expense.supplier} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ex-amount">{m.ledger_amount()}</Field.FieldLabel>
			<Input
				id="ex-amount"
				type="number"
				min="0.01"
				step="0.01"
				required
				bind:value={expense.euros}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ex-on">{m.ledger_paid_on()}</Field.FieldLabel>
			<DatePicker id="ex-on" required bind:value={expense.on} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ex-account">{m.ledger_account()}</Field.FieldLabel>
			<Choice
				id="ex-account"
				required
				items={active.map((a) => ({ value: a.id, label: a.name }))}
				bind:value={expense.account}
			/>
		</Field.Field>
		<Field.Field hidden={openCenters.length === 0}>
			<Field.FieldLabel for="ex-center">{m.ledger_cost_center()}</Field.FieldLabel>
			<Choice
				id="ex-center"
				items={[
					{ value: '', label: m.ledger_no_center() },
					...openCenters.map((c) => ({ value: c.id, label: c.name }))
				]}
				bind:value={expense.center}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ex-tag">{m.ledger_tag()}</Field.FieldLabel>
			<Choice
				id="ex-tag"
				items={[
					{ value: '', label: m.ledger_no_tag() },
					...data.tags.map((t) => ({ value: t.id, label: t.name }))
				]}
				bind:value={expense.tag}
			/>
		</Field.Field>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="ex-file">{m.ledger_receipt_file()}</Field.FieldLabel>
			<Input id="ex-file" type="file" accept="application/pdf,image/*" bind:files={file} />
		</Field.Field>
	</FormSection>
</FormPage>
