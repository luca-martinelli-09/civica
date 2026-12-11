<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Input } from '#lib/components/ui/input/index.js';
	import { longDate } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le richieste di un bene arrivate dal portale: evase (dopo la consegna) o rifiutate. */
	let { requests }: { requests: Schemas['LoanRequest'][] } = $props();
	let notes = $state<Record<string, string>>({});
	let error = $state<string | null>(null);

	async function decide(r: Schemas['LoanRequest'], status: 'fulfilled' | 'rejected') {
		error = null;
		try {
			await api(`/loan-requests/${r.id}/decision`, {
				method: 'POST',
				body: { status, note: notes[r.id] || null } satisfies Schemas['LoanRequestDecision']
			});
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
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
{#snippet dateCell(r: Schemas['LoanRequest'])}{longDate(r.created_at)}{/snippet}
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
		{#if error}<ErrorAlert message={error} />{/if}
		<DataTable
			rows={requests}
			key={(r) => r.id}
			name={(r) => r.person_name}
			label={m.loan_requests_title()}
			{columns}
			{menu}
			sortParam="ordine_richieste"
		/>
	</PageSection>
{/if}
