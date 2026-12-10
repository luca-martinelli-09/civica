<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import { searchParties } from '#lib/search.js';
	import FormPage from '#lib/components/app/form-page.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Spesa con giustificativo, su una pagina sua. */
	let { data }: PageProps = $props();

	const active = $derived(data.accounts.accounts.filter((a) => a.active));
	const openCenters = $derived(data.centers.filter((c) => !c.closed_on));
	// svelte-ignore state_referenced_locally
	let expense = $state({
		account: active.find((a) => a.kind === 'bank')?.id ?? active[0]?.id ?? '',
		supplier: '',
		party: null as ComboItem | null,
		description: '',
		euros: 0,
		on: new Date().toISOString().slice(0, 10),
		center: '',
		tag: ''
	});
	let file = $state<FileList | undefined>();
	async function saveExpense() {
		const saved = await api<Schemas['Saved']>('/expenses', {
			method: 'POST',
			body: {
				cash_account_id: expense.account,
				organization_id: null,
				party_id: expense.party?.value ?? null,
				supplier: expense.supplier || null,
				description: expense.description,
				amount_cents: Math.round(expense.euros * 100),
				paid_on: expense.on,
				cost_center_id: expense.center || null,
				tag_ids: expense.tag ? [expense.tag] : []
			} satisfies Schemas['ExpenseInput']
		});
		const f = file?.[0];
		if (f) {
			const res = await fetch(
				`/api/expenses/${saved.id}/attachment?${new URLSearchParams({ name: f.name })}`,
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
		await goto(resolve('/(app)/contabilita'), { invalidateAll: true });
	}
</script>

<svelte:head><title>{m.ledger_new_expense()} · {m.app_name()}</title></svelte:head>

<PageHeader
	back={{ href: resolve('/(app)/contabilita'), label: m.ledger_title() }}
	title={m.ledger_new_expense()}
	description={m.ledger_expense_hint()}
/>

<FormPage cancelHref={resolve('/(app)/contabilita')} onsubmit={saveExpense}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="ex-desc">{m.ledger_description_label()}</Field.FieldLabel>
			<Input id="ex-desc" required bind:value={expense.description} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ex-party">{m.ledger_supplier_party()}</Field.FieldLabel>
			<Combobox id="ex-party" search={searchParties} bind:value={expense.party} />
			<Field.FieldDescription>{m.ledger_supplier_party_help()}</Field.FieldDescription>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-3">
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
		</div>
		<Field.Field>
			<Field.FieldLabel for="ex-file">{m.ledger_receipt_file()}</Field.FieldLabel>
			<Input id="ex-file" type="file" accept="application/pdf,image/*" bind:files={file} />
		</Field.Field>
	</Field.FieldGroup>
</FormPage>
