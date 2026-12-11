<script lang="ts">
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import EuroIcon from '@lucide/svelte/icons/euro';
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import MailIcon from '@lucide/svelte/icons/mail';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import UserIcon from '@lucide/svelte/icons/user';
	import { goto, invalidateAll } from '$app/navigation';
	import { page } from '$app/state';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import DocumentDialog from '#lib/components/accounting/document-dialog.svelte';
	import DocumentEmailDialog, {
		type EmailTarget
	} from '#lib/components/accounting/document-email-dialog.svelte';
	import InvoiceCreditNoteDialog from '#lib/components/accounting/invoice-credit-note-dialog.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import RowMenu, { type RowAction } from '#lib/components/app/row-menu.svelte';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date, dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { toast } from '#lib/toast.svelte.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	type Row = {
		id: string;
		kind: 'invoice' | 'credit_note' | 'estimate';
		number: string;
		issued_on: string;
		party: string;
		total_cents: number;
		/** `issued` o `draft` per le fatture; per i preventivi lo stato del preventivo. */
		status: string;
		note: string | null;
		estimate: Schemas['Estimate'] | null;
		draft: Schemas['InvoiceDraft'] | null;
		invoice: Schemas['InvoiceSummary'] | null;
		/** L'ultimo invio per email. */
		emailed: { at: string; to: string } | null;
	};
	const emailed = (at?: string | null, to?: string | null) => (at && to ? { at, to } : null);
	const rows = $derived<Row[]>([
		...data.invoices.map((i): Row => ({
			id: i.id,
			kind: i.kind === 'credit_note' ? 'credit_note' : 'invoice',
			number: i.number,
			issued_on: i.issued_on,
			party: i.party_name ?? '—',
			// le note di credito tolgono dal totale
			total_cents: i.kind === 'credit_note' ? -i.total_cents : i.total_cents,
			status: 'issued',
			note:
				i.kind === 'credit_note'
					? m.invoice_credit_note_of({ number: i.related_number ?? '' })
					: i.credited_cents > 0
						? m.invoice_credited({ amount: money(i.credited_cents) })
						: null,
			estimate: null,
			draft: null,
			invoice: i,
			emailed: emailed(i.emailed_at, i.emailed_to)
		})),
		...data.drafts.map((d): Row => ({
			id: d.id,
			kind: 'invoice',
			number: '',
			issued_on: '',
			party: d.party_name ?? '—',
			total_cents: d.total_cents,
			status: 'draft',
			note: null,
			estimate: null,
			draft: d,
			invoice: null,
			emailed: null
		})),
		...data.estimates.map((e): Row => ({
			id: e.id,
			kind: 'estimate',
			number: e.number,
			issued_on: e.issued_on,
			party: e.party_name ?? '—',
			total_cents: e.total_cents,
			status: e.status,
			note: e.invoice_number ? m.estimate_became({ number: e.invoice_number }) : null,
			estimate: e,
			draft: null,
			invoice: null,
			emailed: emailed(e.emailed_at, e.emailed_to)
		}))
	]);

	const statusLabel: Record<string, () => string> = {
		draft: m.invoice_draft,
		issued: m.docs_history_issued,
		open: m.estimate_open,
		accepted: m.estimate_accepted,
		rejected: m.estimate_rejected,
		invoiced: m.estimate_invoiced
	};
	const params = $derived(page.url.searchParams);
	const kind = $derived(params.get('tipo') ?? '');
	const status = $derived(params.get('stato') ?? '');
	const party = $derived(params.get('destinatario') ?? '');
	const from = $derived(params.get('dal') ?? '');
	const to = $derived(params.get('al') ?? '');
	const min = $derived(params.get('importo_da') ?? '');
	const max = $derived(params.get('importo_a') ?? '');
	const sent = $derived(params.get('email') ?? '');
	const q = $derived(params.get('cerca') ?? '');
	const parties = $derived([...new Set(rows.map((r) => r.party))].filter((p) => p !== '—').sort());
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
			options: parties.map((p) => ({ value: p, label: p }))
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
	const kindOk = (r: Row) => !kind || (kind === 'draft' ? !!r.draft : r.kind === kind && !r.draft);
	const shown = $derived(
		rows.filter(
			(r) =>
				kindOk(r) &&
				(!status || r.status === status) &&
				(!party || r.party === party) &&
				(!from || (r.issued_on && r.issued_on >= from)) &&
				(!to || (r.issued_on && r.issued_on <= to)) &&
				(!min || Math.abs(r.total_cents) >= Number(min) * 100) &&
				(!max || Math.abs(r.total_cents) <= Number(max) * 100) &&
				(!sent || !!r.emailed === (sent === '1')) &&
				(!q || `${r.number} ${r.party}`.toLowerCase().includes(q.toLowerCase()))
		)
	);
	function clearFilters() {
		const next = cleared(params, filterFields, ['cerca']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}
	const total = $derived(shown.reduce((s, r) => s + r.total_cents, 0));
	const pdf = (r: Row) =>
		r.draft
			? `/api/invoice-drafts/${r.id}/pdf`
			: r.kind === 'invoice'
				? `/api/fiscal-documents/${r.id}/pdf`
				: `/api/estimates/${r.id}/pdf`;

	let dialogOpen = $state(false);
	let dialogKind = $state<'invoice' | 'estimate'>('invoice');
	let editing = $state<Schemas['Estimate'] | null>(null);
	let editingDraft = $state<Schemas['InvoiceDraft'] | null>(null);
	let issuing = $state<Row | null>(null);
	function create(k: 'invoice' | 'estimate') {
		editing = null;
		editingDraft = null;
		dialogKind = k;
		dialogOpen = true;
	}

	let error = $state<string | null>(null);
	let crediting = $state<Schemas['InvoiceSummary'] | null>(null);
	let emailing = $state<EmailTarget | null>(null);
	const kindName = (r: Row) =>
		r.kind === 'invoice'
			? m.docs_history_invoice()
			: r.kind === 'credit_note'
				? m.invoice_credit_note()
				: m.docs_history_estimate();
	async function act(path: string, body?: Schemas['EstimateStatus']) {
		error = null;
		try {
			await api(path, { method: 'POST', body });
			toast(m.done());
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' ')
					: m.error_internal();
		}
	}

	function actionsOf(r: Row): RowAction[] {
		const items: RowAction[] = [{ label: m.docs_open_pdf(), href: pdf(r) }];
		if (!r.draft)
			items.push({
				label: m.doc_email_action(),
				onselect: () =>
					(emailing = {
						path: r.estimate ? `/estimates/${r.id}` : `/fiscal-documents/${r.id}`,
						name: `${kindName(r)} ${r.number}`
					})
			});
		if (r.draft) {
			const d = r.draft;
			items.push(
				{
					label: m.invoice_draft_edit(),
					onselect: () => ((editing = null), (editingDraft = d), (dialogOpen = true))
				},
				{ label: m.invoice_issue(), onselect: () => (issuing = r) }
			);
		} else if (r.invoice) {
			const i = r.invoice;
			items.push({ label: m.docs_download_xml(), href: `/api/invoices/${r.id}/xml` });
			if (r.kind === 'invoice')
				items.push({
					label: m.credit_note_action(),
					disabled: i.credited_cents >= i.total_cents,
					onselect: () => (crediting = i)
				});
		} else if (r.estimate) {
			const e = r.estimate;
			const to = (status: Schemas['EstimateStatus']['status']) => () =>
				act(`/estimates/${e.id}/status`, { status });
			if (e.status === 'open') {
				items.push(
					{
						label: m.estimate_edit(),
						onselect: () => ((editingDraft = null), (editing = e), (dialogOpen = true))
					},
					{ label: m.estimate_accept(), onselect: to('accepted') },
					{ label: m.estimate_reject(), onselect: to('rejected') }
				);
			} else if (e.status === 'rejected') {
				items.push({ label: m.estimate_reopen(), onselect: to('open') });
			}
			if (e.status === 'open' || e.status === 'accepted') {
				items.push({
					label: m.estimate_to_invoice(),
					onselect: () => act(`/estimates/${e.id}/invoice`)
				});
			}
		}
		return items;
	}

	const columns: Column<Row>[] = [
		{
			label: m.docs_history_kind(),
			cell: documentCell,
			primary: true,
			sort: 'numero',
			value: (r) => r.number
		},
		// le bozze, senza data, in cima ai più recenti
		{ label: m.pay_col_date(), cell: dateCell, sort: 'data', value: (r) => r.issued_on || '9' },
		{ label: m.docs_recipient(), cell: partyCell, sort: 'destinatario', value: (r) => r.party },
		{
			label: m.pay_col_amount(),
			cell: amountCell,
			right: true,
			end: true,
			sort: 'importo',
			value: (r) => r.total_cents
		},
		{
			label: m.pay_col_status(),
			cell: statusCell,
			sort: 'stato',
			value: (r) => statusLabel[r.status]?.() ?? r.status
		}
	];
</script>

<PageHeader title={m.docs_title()} description={m.docs_description()}>
	<Button onclick={() => create('invoice')}>
		<PlusIcon data-icon="inline-start" />
		{m.invoice_new()}
	</Button>
	<Button variant="outline" onclick={() => create('estimate')}>{m.estimate_new()}</Button>
</PageHeader>

{#if error}<ErrorAlert message={error} />{/if}

{#snippet menu(r: Row)}
	<RowMenu
		name={r.number || m.invoice_draft()}
		actions={actionsOf(r)}
		remove={r.draft
			? {
					label: m.invoice_draft_delete(),
					hint: m.invoice_draft_delete_hint(),
					run: () => api(`/invoice-drafts/${r.id}`, { method: 'DELETE' })
				}
			: undefined}
	/>
{/snippet}

{#snippet documentCell(r: Row)}
	<span class="font-medium"
		>{kindName(r)}
		{r.number || m.invoice_draft_unnumbered()}</span
	>
	{#if r.note}<span class="block text-xs text-muted-foreground">{r.note}</span>{/if}
	{#if r.emailed}<span class="block text-xs text-muted-foreground"
			>{m.doc_email_last({ to: r.emailed.to, date: dateTime(r.emailed.at) })}</span
		>{/if}
{/snippet}
{#snippet dateCell(r: Row)}{r.issued_on ? date(r.issued_on) : '—'}{/snippet}
{#snippet partyCell(r: Row)}{r.party}{/snippet}
{#snippet amountCell(r: Row)}{money(r.total_cents)}{/snippet}
{#snippet statusCell(r: Row)}
	<Badge variant={r.status === 'rejected' ? 'destructive' : 'outline'}
		>{statusLabel[r.status]?.() ?? r.status}</Badge
	>
{/snippet}
{#snippet newInvoice()}
	<Button size="sm" variant="outline" onclick={() => create('invoice')}>
		{m.invoice_new()}
	</Button>
{/snippet}

<section class="flex flex-col gap-4" aria-label={m.docs_title()}>
	<FilterBar fields={filterFields} searchLabel={m.docs_search()} />

	<DataTable
		rows={shown}
		key={(r) => r.kind + r.id}
		label={m.docs_title()}
		name={(r) => r.number}
		columns={columns.map((c) => (c.right ? { ...c, total: money(total) } : c))}
		{menu}
		showTotals
		empty={{
			title: m.docs_empty_title(),
			description: m.docs_empty_hint(),
			action: newInvoice
		}}
		filtered={filtering(params, filterFields, ['cerca'])}
		defaultSort="-data"
		onclear={clearFilters}
	/>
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
	title={m.invoice_issue_confirm({ party: issuing?.party ?? '' })}
	description={m.invoice_issue_hint()}
	submitLabel={m.invoice_issue()}
	doneMessage={m.invoice_issued()}
	onsubmit={() => api(`/invoice-drafts/${issuing!.id}/issue`, { method: 'POST' })}
/>

<InvoiceCreditNoteDialog bind:invoice={crediting} />
<DocumentEmailDialog bind:target={emailing} />
