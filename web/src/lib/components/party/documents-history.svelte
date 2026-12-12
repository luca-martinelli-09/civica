<script lang="ts">
	import { untrack } from 'svelte';
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import DocumentLines from '#lib/components/accounting/document-lines.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { date } from '#lib/format.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Fatture, note di credito e preventivi intestati a una persona o a un'organizzazione: solo lo storico, si
	 * creano e si gestiscono in Contabilità. */
	let { party }: { party: string } = $props();

	type Doc = {
		id: string;
		kind: 'invoice' | 'credit_note' | 'estimate';
		number: string;
		issued_on: string;
		total_cents: number;
		status: string | null;
		pdf: string;
	};
	let docs = $state<Doc[] | null>(null);
	let error = $state<string | null>(null);

	const estimateStatus: Record<string, () => string> = {
		open: m.estimate_open,
		accepted: m.estimate_accepted,
		rejected: m.estimate_rejected,
		invoiced: m.estimate_invoiced
	};
	const kindName = {
		invoice: m.docs_history_invoice,
		credit_note: m.invoice_credit_note,
		estimate: m.docs_history_estimate
	};
	const docName = (d: Doc) => `${kindName[d.kind]()} ${d.number}`;
	const columns: Column<Doc>[] = [
		{ label: m.docs_history_kind(), cell: nameCell, primary: true },
		{ label: m.pay_col_date(), cell: dateCell },
		{ label: m.pay_col_amount(), cell: amountCell, right: true, end: true },
		{ label: m.pay_col_status(), cell: statusCell }
	];

	async function load() {
		error = null;
		try {
			const [invoices, estimates] = await Promise.all([
				api<Schemas['Invoice'][]>(`/parties/${party}/invoices`),
				api<Schemas['Estimate'][]>(`/parties/${party}/estimates`)
			]);
			docs = [
				...invoices.map((i): Doc => ({
					id: i.id,
					kind: i.kind === 'credit_note' ? 'credit_note' : 'invoice',
					number: i.number,
					issued_on: i.issued_on,
					total_cents: i.kind === 'credit_note' ? -i.total_cents : i.total_cents,
					status: null,
					pdf: `/api/fiscal-documents/${i.id}/pdf`
				})),
				...estimates.map((e): Doc => ({
					id: e.id,
					kind: 'estimate',
					number: e.number,
					issued_on: e.issued_on,
					total_cents: e.total_cents,
					status: e.status,
					pdf: `/api/estimates/${e.id}/pdf`
				}))
			].sort((a, b) => b.issued_on.localeCompare(a.issued_on));
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	$effect(() => {
		void party;
		untrack(load);
	});
</script>

{#snippet nameCell(d: Doc)}<span class="font-medium">{docName(d)}</span>{/snippet}
{#snippet dateCell(d: Doc)}{date(d.issued_on)}{/snippet}
{#snippet amountCell(d: Doc)}{money(d.total_cents)}{/snippet}
{#snippet statusCell(d: Doc)}
	{#if d.kind === 'credit_note'}
		<Badge variant="secondary">{m.invoice_credit_note()}</Badge>
	{:else}
		<Badge variant="outline">
			{d.status ? (estimateStatus[d.status]?.() ?? d.status) : m.docs_history_issued()}
		</Badge>
	{/if}
{/snippet}
{#snippet details(d: Doc)}
	<DocumentLines kind={d.kind === 'estimate' ? 'estimate' : 'fiscal_document'} id={d.id} />
{/snippet}
{#snippet menu(d: Doc)}
	<Button
		variant="ghost"
		size="icon-sm"
		href={d.pdf}
		target="_blank"
		aria-label={m.docs_history_open_pdf({ number: d.number })}
	>
		<FileTextIcon />
	</Button>
{/snippet}

<PageSection bare title={m.docs_history_title()}>
	{#snippet description()}{m.docs_history_description()}{/snippet}
	{#if error}<ErrorAlert message={error} />{/if}
	{#if docs === null}
		{#if !error}<Skeleton class="h-24 w-full rounded-xl" />{/if}
	{:else}
		<DataTable
			rows={docs}
			key={(d) => d.id}
			name={docName}
			label={m.docs_history_title()}
			{columns}
			{menu}
			{details}
			detailsLabel={m.docs_lines_toggle()}
			empty={{ title: m.docs_history_empty() }}
		/>
	{/if}
</PageSection>
