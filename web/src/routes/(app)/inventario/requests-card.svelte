<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le richieste di un bene arrivate dal portale: evase (dopo la consegna) o rifiutate. */
	let { requests }: { requests: Schemas['LoanRequest'][] } = $props();
	let notes = $state<Record<string, string>>({});

	type Status = 'fulfilled' | 'rejected';
	const send = (id: string, status: Status, note: string | null) =>
		api(`/loan-requests/${id}/decision`, {
			method: 'POST',
			body: { status, note } satisfies Schemas['LoanRequestDecision']
		});

	let confirmation = $state<Confirmation | null>(null);
	const decide = (r: Schemas['LoanRequest'], status: Status) =>
		(confirmation = {
			title: status === 'fulfilled' ? m.loan_requests_bulk_fulfil() : m.loan_requests_reject(),
			detail: [r.person_name, r.category_name, notes[r.id]].filter(Boolean).join(' · '),
			action: m.confirm_yes(),
			run: async () => {
				await send(r.id, status, notes[r.id] || null);
				selected = selected.filter((k) => k !== r.id);
			}
		});

	// azioni in blocco sulle richieste spuntate: la nota della finestra vale dove la riga non ne ha
	let selected = $state<string[]>([]);
	// le richieste evase nel frattempo (o da un altro operatore) escono dalla selezione
	$effect(() => {
		const open = new Set(requests.map((r) => r.id));
		if (selected.some((k) => !open.has(k))) selected = selected.filter((k) => open.has(k));
	});
	let bulk = $state<Status | null>(null);
	let bulkOpen = $state(false);
	let bulkNote = $state('');
	function openBulk(status: Status) {
		bulk = status;
		bulkNote = '';
		bulkOpen = true;
	}
	async function bulkSubmit() {
		const status = bulk!;
		const failed: string[] = [];
		let last = '';
		for (const id of selected) {
			try {
				await send(id, status, notes[id]?.trim() || bulkNote.trim() || null);
			} catch (e) {
				failed.push(id);
				last = e instanceof ApiError ? e.message : m.error_internal();
			}
		}
		selected = failed;
		if (failed.length) {
			await reload();
			throw new UserError(m.loan_requests_bulk_failed({ count: failed.length, error: last }));
		}
	}
	const columns: Column<Schemas['LoanRequest']>[] = [
		{
			label: m.loan_requests_col_person(),
			cell: personCell,
			primary: true,
			sort: 'persona',
			value: (r) => r.person_name
		},
		{
			label: m.loan_requests_col_category(),
			cell: categoryCell,
			sort: 'categoria',
			value: (r) => r.category_name
		},
		{
			label: m.loan_requests_col_date(),
			cell: dateCell,
			from: 'lg',
			sort: 'data',
			value: (r) => r.created_at
		},
		{ label: m.loan_requests_col_note(), cell: noteCell, from: 'lg', has: (r) => !!r.note },
		{ label: m.loan_requests_answer(), cell: answerCell }
	];
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- le schede vengono da resolve(), più la sezione -->

{#snippet personCell(r: Schemas['LoanRequest'])}
	<a
		class="font-medium underline-offset-2 hover:underline"
		href={`${resolve('/(app)/persone/[id]', { id: r.person_id })}?sezione=inventario`}
		>{r.person_name}</a
	>
{/snippet}
{#snippet categoryCell(r: Schemas['LoanRequest'])}{r.category_name}{/snippet}
{#snippet dateCell(r: Schemas['LoanRequest'])}{date(r.created_at)}{/snippet}
{#snippet noteCell(r: Schemas['LoanRequest'])}{r.note ?? ''}{/snippet}
{#snippet answerCell(r: Schemas['LoanRequest'])}
	<Input
		class="min-w-48"
		aria-label={m.loan_requests_answer()}
		placeholder={m.loan_requests_answer()}
		bind:value={notes[r.id]}
	/>
{/snippet}
{#snippet menu(r: Schemas['LoanRequest'])}
	<RowMenu
		name={r.person_name}
		actions={[
			{ label: m.loan_requests_fulfil(), onselect: () => decide(r, 'fulfilled') },
			{ label: m.loan_requests_reject(), onselect: () => decide(r, 'rejected') }
		]}
	/>
{/snippet}

{#if requests.length}
	<PageSection bare title={m.loan_requests_title()} count={requests.length}>
		{#snippet description()}{m.loan_requests_hint()}{/snippet}
		<DataTable
			rows={requests}
			key={(r) => r.id}
			name={(r) => r.person_name}
			label={m.loan_requests_title()}
			{columns}
			{menu}
			sortParam="ordine_richieste"
			bind:selected
		/>
		<SelectionBar
			count={selected.length}
			label={m.loan_requests_selected({ count: selected.length })}
			onclear={() => (selected = [])}
		>
			<Button size="sm" onclick={() => openBulk('fulfilled')}
				>{m.loan_requests_bulk_fulfil()}</Button
			>
			<Button size="sm" variant="outline" onclick={() => openBulk('rejected')}
				>{m.loan_requests_reject()}</Button
			>
		</SelectionBar>
	</PageSection>

	<FormDialog
		bind:open={bulkOpen}
		title={bulk === 'rejected' ? m.loan_requests_reject() : m.loan_requests_bulk_fulfil()}
		description={m.loan_requests_selected({ count: selected.length })}
		submitLabel={bulk === 'rejected' ? m.loan_requests_reject() : m.loan_requests_bulk_fulfil()}
		destructive={bulk === 'rejected'}
		onsubmit={bulkSubmit}
	>
		<Field.Field>
			<Field.FieldLabel for="loan-bulk-note">{m.loan_requests_bulk_note()}</Field.FieldLabel>
			<Input id="loan-bulk-note" maxlength={1000} bind:value={bulkNote} />
			<Field.FieldDescription>{m.loan_requests_bulk_note_hint()}</Field.FieldDescription>
		</Field.Field>
	</FormDialog>
{/if}

<ConfirmDialog bind:confirmation />
