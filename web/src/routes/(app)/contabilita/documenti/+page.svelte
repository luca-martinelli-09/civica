<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import EuroIcon from '@lucide/svelte/icons/euro';
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import MailIcon from '@lucide/svelte/icons/mail';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import UserIcon from '@lucide/svelte/icons/user';
	import { reload } from '#lib/reload.js';
	import { page } from '$app/state';
	import { untrack } from 'svelte';
	import { SvelteMap } from 'svelte/reactivity';
	import { api, type Schemas } from '#lib/api.js';
	import DocumentDialog from '#lib/components/accounting/document-dialog.svelte';
	import DocumentLines from '#lib/components/accounting/document-lines.svelte';
	import DocumentEmailDialog, {
		type EmailTarget
	} from '#lib/components/accounting/document-email-dialog.svelte';
	import InvoiceCreditNoteDialog from '#lib/components/accounting/invoice-credit-note-dialog.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import RowMenu, { type RowAction } from '#lib/components/app/row-menu.svelte';
	import DocumentsIssue from '#lib/components/app/documents-issue.svelte';
	import DocumentsPdf from '#lib/components/app/documents-pdf.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { batch } from '#lib/batch.js';
	import { allPages, filtering, type FilterField, clearFilters } from '#lib/filters.js';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date, dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	type Row = Schemas['BillingDocumentRow'];
	const rows = $derived(data.documents.items);

	// in blocco: invio per email e zip dei PDF, solo per fatture e note di credito emesse
	const BUNDLE: Record<string, Schemas['BundleKind']> = {
		estimate: 'estimate',
		draft: 'invoice_draft'
	};
	let selected = $state<string[]>([]);
	const seen = new SvelteMap<string, Row>();
	$effect(() => {
		for (const r of rows) seen.set(r.kind + r.id, r);
	});
	// cambiando i filtri la selezione si azzera: «tutti» vuol dire tutti i filtrati
	const filterKey = $derived(data.filterKey);
	$effect.pre(() => {
		void filterKey;
		untrack(() => (selected = []));
	});
	async function selectAll() {
		const all = await allPages<Row>(`/billing-documents?${data.query}`);
		for (const r of all) seen.set(r.kind + r.id, r);
		selected = all.map((r) => r.kind + r.id);
	}
	const fiscal = $derived(
		selected.flatMap((k) => {
			const r = seen.get(k);
			return r && (r.kind === 'invoice' || r.kind === 'credit_note') ? [r.id] : [];
		})
	);
	const drafts = $derived(
		selected.flatMap((k) => {
			const r = seen.get(k);
			return r?.kind === 'draft' ? [r.id] : [];
		})
	);
	const printable = $derived(
		selected.flatMap((k) => {
			const r = seen.get(k);
			return r ? [{ kind: BUNDLE[r.kind] ?? 'fiscal_document', id: r.id }] : [];
		})
	);
	let mailing = $state(false);
	const mailSelected = () =>
		batch(
			'/fiscal-documents/emails',
			{ fiscal_document_ids: fiscal } satisfies Schemas['FiscalDocumentBulkEmail'],
			async (ids) => {
				selected = selected.filter((k) => ids.some((id) => k.endsWith(id)));
				await reload();
			}
		).then(() => (selected = []));
	const noteOf = (r: Row) =>
		r.kind === 'credit_note'
			? m.invoice_credit_note_of({ number: r.related_number ?? '' })
			: r.kind === 'invoice' && r.credited_cents > 0
				? m.invoice_credited({ amount: money(r.credited_cents) })
				: r.invoice_number
					? m.estimate_became({ number: r.invoice_number })
					: null;

	const statusLabel: Record<string, () => string> = {
		draft: m.invoice_draft,
		issued: m.docs_history_issued,
		open: m.estimate_open,
		accepted: m.estimate_accepted,
		rejected: m.estimate_rejected,
		invoiced: m.estimate_invoiced
	};
	const params = $derived(page.url.searchParams);
	const filterFields = $derived<FilterField[]>([
		{
			key: 'tipo',
			label: m.docs_kind_filter(),
			icon: FileTextIcon,
			kind: 'select',
			options: [
				{ value: 'invoice', label: m.docs_tab_invoices() },
				{ value: 'credit_note', label: m.invoice_credit_notes() },
				{ value: 'estimate', label: m.docs_tab_estimates() },
				{ value: 'draft', label: m.invoice_draft() }
			]
		},
		{
			key: 'stato',
			label: m.pay_col_status(),
			icon: CircleDotIcon,
			kind: 'select',
			options: Object.entries(statusLabel).map(([value, label]) => ({ value, label: label() }))
		},
		{
			key: 'destinatario',
			label: m.docs_recipient(),
			icon: UserIcon,
			kind: 'select',
			nullable: true,
			options: data.documents.recipients.map((r) => ({ value: r.id, label: r.name }))
		},
		{
			key: 'periodo',
			label: m.lc_period(),
			icon: CalendarIcon,
			kind: 'date-range',
			params: ['dal', 'al']
		},
		{ key: 'importo', label: m.lc_amount(), icon: EuroIcon, kind: 'amount-range' },
		{ key: 'email', label: m.lc_emailed(), icon: MailIcon, kind: 'bool' }
	]);
	const pdf = (r: Row) =>
		r.kind === 'draft'
			? `/api/invoice-drafts/${r.id}/pdf`
			: r.kind === 'estimate'
				? `/api/estimates/${r.id}/pdf`
				: `/api/fiscal-documents/${r.id}/pdf`;

	let dialogOpen = $state(false);
	let dialogKind = $state<'invoice' | 'estimate'>('invoice');
	let editing = $state<Row | null>(null);
	let editingDraft = $state<Row | null>(null);
	let issuing = $state<Row | null>(null);
	function create(k: 'invoice' | 'estimate') {
		editing = null;
		editingDraft = null;
		dialogKind = k;
		dialogOpen = true;
	}

	let crediting = $state<Row | null>(null);
	let emailing = $state<EmailTarget | null>(null);
	const kindName = (r: Row) =>
		r.kind === 'invoice' || r.kind === 'draft'
			? m.docs_history_invoice()
			: r.kind === 'credit_note'
				? m.invoice_credit_note()
				: m.docs_history_estimate();
	let confirmation = $state<Confirmation | null>(null);
	const act = (r: Row, action: string, path: string, body?: Schemas['EstimateStatus']) =>
		(confirmation = {
			title: action,
			detail: `${kindName(r)} ${r.number} · ${money(r.total_cents)}`,
			action,
			run: () => api(path, { method: 'POST', body })
		});

	function actionsOf(r: Row): RowAction[] {
		const items: RowAction[] = [{ label: m.docs_open_pdf(), href: pdf(r) }];
		if (r.kind !== 'draft')
			items.push({
				label: m.doc_email_action(),
				onselect: () =>
					(emailing = {
						path: r.kind === 'estimate' ? `/estimates/${r.id}` : `/fiscal-documents/${r.id}`,
						name: `${kindName(r)} ${r.number}`
					})
			});
		if (r.kind === 'draft') {
			items.push(
				{
					label: m.invoice_draft_edit(),
					onselect: () => ((editing = null), (editingDraft = r), (dialogOpen = true))
				},
				{ label: m.invoice_issue(), onselect: () => (issuing = r) }
			);
		} else if (r.kind === 'estimate') {
			const to = (label: string, status: Schemas['EstimateStatus']['status']) => ({
				label,
				onselect: () => act(r, label, `/estimates/${r.id}/status`, { status })
			});
			if (r.status === 'open') {
				items.push(
					{
						label: m.estimate_edit(),
						onselect: () => ((editingDraft = null), (editing = r), (dialogOpen = true))
					},
					to(m.estimate_accept(), 'accepted'),
					to(m.estimate_reject(), 'rejected')
				);
			} else if (r.status === 'rejected') {
				items.push(to(m.estimate_reopen(), 'open'));
			}
			if (r.status === 'open' || r.status === 'accepted') {
				items.push({
					label: m.estimate_to_invoice(),
					onselect: () => act(r, m.estimate_to_invoice(), `/estimates/${r.id}/invoice`)
				});
			}
		} else {
			items.push({ label: m.docs_download_xml(), href: `/api/invoices/${r.id}/xml` });
			if (r.kind === 'invoice')
				items.push({
					label: m.credit_note_action(),
					disabled: r.credited_cents >= r.total_cents,
					onselect: () => (crediting = r)
				});
		}
		return items;
	}

	const columns = $derived<Column<Row>[]>([
		{ label: m.docs_history_kind(), cell: documentCell, primary: true, sort: 'numero' },
		{ label: m.pay_col_date(), cell: dateCell, sort: 'data' },
		{ label: m.docs_recipient(), cell: partyCell, sort: 'destinatario' },
		{
			label: m.pay_col_amount(),
			cell: amountCell,
			right: true,
			end: true,
			sort: 'importo',
			total: money(data.documents.total_cents)
		},
		{ label: m.pay_col_status(), cell: statusCell }
	]);
</script>

<PageHeader title={m.docs_title()} description={m.docs_description()}>
	<Button variant="outline" onclick={() => create('estimate')}>
		<PlusIcon data-icon="inline-start" />
		{m.estimate_new()}
	</Button>
	<Button onclick={() => create('invoice')}>
		<PlusIcon data-icon="inline-start" />
		{m.invoice_new()}
	</Button>
</PageHeader>

{#snippet menu(r: Row)}
	<RowMenu
		name={r.number || m.invoice_draft()}
		actions={actionsOf(r)}
		remove={r.kind === 'draft'
			? {
					label: m.invoice_draft_delete(),
					hint: m.invoice_draft_delete_hint(),
					run: () => api(`/invoice-drafts/${r.id}`, { method: 'DELETE' })
				}
			: r.kind === 'estimate' && r.status === 'open'
				? { run: () => api(`/estimates/${r.id}`, { method: 'DELETE' }) }
				: undefined}
	/>
{/snippet}

{#snippet documentCell(r: Row)}
	<span class="font-medium"
		>{kindName(r)}
		{r.number || m.invoice_draft_unnumbered()}</span
	>
	{@const note = noteOf(r)}
	{#if note}<span class="block text-xs text-muted-foreground">{note}</span>{/if}
	{#if r.emailed_at && r.emailed_to}<span class="block text-xs text-muted-foreground"
			>{m.doc_email_last({ to: r.emailed_to, date: dateTime(r.emailed_at) })}</span
		>{/if}
{/snippet}
{#snippet dateCell(r: Row)}{r.issued_on ? date(r.issued_on) : '—'}{/snippet}
{#snippet partyCell(r: Row)}{r.party_name ?? '—'}{/snippet}
{#snippet amountCell(r: Row)}{money(r.total_cents)}{/snippet}
{#snippet statusCell(r: Row)}
	<Badge variant={r.status === 'rejected' ? 'destructive' : 'outline'}
		>{statusLabel[r.status]?.() ?? r.status}</Badge
	>
{/snippet}
{#snippet details(r: Row)}
	<DocumentLines
		kind={r.kind === 'draft'
			? 'invoice_draft'
			: r.kind === 'estimate'
				? 'estimate'
				: 'fiscal_document'}
		id={r.id}
	/>
{/snippet}
{#snippet newInvoice()}
	<Button size="sm" variant="outline" onclick={() => create('invoice')}>
		<PlusIcon data-icon="inline-start" />
		{m.invoice_new()}
	</Button>
{/snippet}

<section class="flex flex-col gap-4" aria-label={m.docs_title()}>
	<FilterBar fields={filterFields} searchLabel={m.docs_search()} />

	<DataTable
		{rows}
		key={(r) => r.kind + r.id}
		label={m.docs_title()}
		name={(r) => r.number ?? m.invoice_draft()}
		{columns}
		{menu}
		{details}
		detailsLabel={m.docs_lines_toggle()}
		paged
		showTotals
		empty={{
			title: m.docs_empty_title(),
			description: m.docs_empty_hint(),
			action: newInvoice
		}}
		filtered={filtering(params, filterFields, ['cerca'])}
		defaultSort="-data"
		onclear={() => clearFilters(filterFields, ['cerca'])}
		bind:selected
	/>
	<SelectionBar
		count={selected.length}
		label={m.docs_selected({ count: selected.length })}
		onclear={() => (selected = [])}
		total={data.documents.total}
		onall={selectAll}
	>
		<Button size="sm" disabled={fiscal.length === 0} onclick={() => (mailing = true)}>
			{m.doc_email_action()}
		</Button>
		<Button
			size="sm"
			variant="outline"
			disabled={fiscal.length === 0 || fiscal.length > 100}
			href={`/api/fiscal-documents/archive?ids=${fiscal.join(',')}`}
		>
			{m.docs_download_pdfs()}
		</Button>
		{#if drafts.length}
			<DocumentsIssue
				kind="invoice"
				ids={drafts}
				label={m.issuance_invoices()}
				onissued={() => ((selected = []), reload())}
			/>
		{/if}
		<DocumentsPdf items={printable} />
	</SelectionBar>
	<Pagination total={data.documents.total} perPage={data.documents.per_page} />
</section>

<DocumentDialog
	bind:open={dialogOpen}
	entities={data.entities}
	{editing}
	draft={editingDraft}
	kind={dialogKind}
/>

<FormDialog
	bind:open={() => issuing !== null, (o) => !o && (issuing = null)}
	title={m.invoice_issue_confirm({ party: issuing?.party_name ?? '' })}
	description={m.invoice_issue_hint()}
	submitLabel={m.invoice_issue()}
	doneMessage={m.invoice_issued()}
	onsubmit={() => api(`/invoice-drafts/${issuing!.id}/issuance`, { method: 'POST' })}
/>

<FormDialog
	bind:open={mailing}
	title={m.doc_email_action()}
	description={m.docs_bulk_email_hint({ count: fiscal.length })}
	submitLabel={m.doc_email_action()}
	onsubmit={mailSelected}
/>

<InvoiceCreditNoteDialog bind:invoice={crediting} />
<DocumentEmailDialog bind:target={emailing} />

<ConfirmDialog bind:confirmation />
