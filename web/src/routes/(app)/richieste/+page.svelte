<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import DocumentsPdf from '#lib/components/app/documents-pdf.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { batch } from '#lib/batch.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { filtering, type FilterField, clearFilters } from '#lib/filters.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Richieste di documenti dal portale: si approvano (nasce l'attestato) o si respingono. */
	let { data }: PageProps = $props();

	const statuses: Record<string, () => string> = {
		requested: m.req_status_requested,
		approved: m.req_status_approved,
		rejected: m.req_status_rejected
	};
	let confirmation = $state<Confirmation | null>(null);
	const approve = (r: { id: string; person_name: string }) =>
		(confirmation = {
			title: m.req_approve(),
			detail: r.person_name,
			action: m.req_approve(),
			run: () =>
				api(`/document-requests/${r.id}/decision`, {
					method: 'POST',
					body: { approve: true, reason: null } satisfies Schemas['DocumentRequestDecision']
				})
		});
	let rejecting = $state('');
	let open = $state(false);
	let reason = $state('');
	// senza `rejecting` la finestra respinge le selezionate
	const reject = () =>
		rejecting
			? api(`/document-requests/${rejecting}/decision`, {
					method: 'POST',
					body: { approve: false, reason } satisfies Schemas['DocumentRequestDecision']
				})
			: decideSelected(false);

	// in blocco: solo le richieste in attesa si spuntano davvero (le altre si saltano)
	let selected = $state<string[]>([]);
	const keep = async (ids: string[]) => {
		selected = ids;
		await reload();
	};
	async function decideSelected(approve: boolean) {
		await batch(
			'/document-requests/decisions',
			{
				request_ids: selected,
				approve,
				reason: approve ? null : reason
			} satisfies Schemas['DocumentRequestBulkDecision'],
			keep
		);
		selected = [];
	}
	const approveSelected = () =>
		(confirmation = {
			title: m.req_approve(),
			detail: m.req_selected({ count: selected.length }),
			action: m.req_approve(),
			run: () => decideSelected(true)
		});

	// ricerca e stato nell'indirizzo
	const fields: FilterField[] = [
		{
			key: 'stato',
			label: m.req_status(),
			icon: CircleDotIcon,
			kind: 'select',
			options: Object.entries(statuses).map(([value, label]) => ({ value, label: label() }))
		},
		{
			key: 'documento',
			label: m.req_kind(),
			icon: FileTextIcon,
			kind: 'select',
			options: [
				{ value: 'attendance', label: m.req_kind_attendance() },
				{ value: 'tax_summary', label: m.req_kind_tax_any() }
			]
		},
		{
			key: 'data',
			label: m.req_date(),
			icon: CalendarIcon,
			kind: 'date-range',
			params: ['dal', 'al']
		}
	];
	const q = $derived(page.url.searchParams);
	// filtri e ordine li applica l'API, una pagina per volta
	const listed = $derived(data.requests.items);

	const columns = $derived<Column<Schemas['DocumentRequest']>[]>([
		{
			label: m.gov_person(),
			cell: person,
			primary: true,
			sort: 'persona'
		},
		{ label: m.req_kind(), cell: kind },
		{ label: m.req_date(), cell: created, sort: 'data' },
		{
			label: m.req_status(),
			cell: status,
			end: true,
			sort: 'stato'
		}
	]);
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
{#snippet person(r: Schemas['DocumentRequest'])}
	<a
		class="font-medium underline-offset-2 hover:underline"
		href={`${resolve('/(app)/persone/[id]', { id: r.person_id })}?sezione=documenti`}
		>{r.person_name}</a
	>
{/snippet}

{#snippet kind(r: Schemas['DocumentRequest'])}
	<span class="flex flex-col">
		<span
			>{r.kind === 'tax_summary'
				? m.req_kind_tax({ year: r.year ?? '' })
				: m.req_kind_attendance()}{r.offer_name ? ` · ${r.offer_name}` : ''}</span
		>
		{#if r.purpose || r.rejection_reason}
			<span class="text-xs text-muted-foreground"
				>{[r.purpose, r.rejection_reason].filter(Boolean).join(' · ')}</span
			>
		{/if}
	</span>
{/snippet}

{#snippet created(r: Schemas['DocumentRequest'])}
	<span class="text-muted-foreground">{dateTime(r.created_at)}</span>
{/snippet}

{#snippet status(r: Schemas['DocumentRequest'])}
	<Badge
		variant={r.status === 'requested'
			? 'default'
			: r.status === 'rejected'
				? 'destructive'
				: 'secondary'}
	>
		{statuses[r.status]?.() ?? r.status}
	</Badge>
{/snippet}

{#snippet rowMenu(r: Schemas['DocumentRequest'])}
	{#if r.status === 'requested'}
		<RowMenu
			name={r.person_name}
			actions={[
				{ label: m.req_approve(), onselect: () => approve(r) },
				{
					label: m.req_reject(),
					onselect: () => ((rejecting = r.id), (reason = ''), (open = true))
				}
			]}
		/>
	{:else if r.issued_document_id}
		<RowMenu
			name={r.person_name}
			actions={[
				{ label: m.req_download(), href: `/api/issued-documents/${r.issued_document_id}/pdf` }
			]}
		/>
	{/if}
{/snippet}

<svelte:head><title>{m.req_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.req_title()} count={data.requests.total} description={m.req_description()} />

<div class="flex flex-col gap-4">
	<FilterBar {fields} searchLabel={m.req_search()} />
	<DataTable
		rows={listed}
		key={(r) => r.id}
		label={m.req_title()}
		{columns}
		menu={rowMenu}
		name={(r) => r.person_name}
		empty={{ title: m.req_empty_title(), description: m.req_none() }}
		filtered={filtering(q, fields, ['cerca'])}
		onclear={() => clearFilters(fields, ['cerca'])}
		bind:selected
		paged
	/>
	<SelectionBar
		count={selected.length}
		label={m.req_selected({ count: selected.length })}
		onclear={() => (selected = [])}
	>
		<Button size="sm" onclick={approveSelected}>{m.req_approve()}</Button>
		<Button
			size="sm"
			variant="outline"
			onclick={() => ((rejecting = ''), (reason = ''), (open = true))}>{m.req_reject()}</Button
		>
		<DocumentsPdf items={selected.map((id) => ({ kind: 'document_request', id }))} />
	</SelectionBar>
	<Pagination total={data.requests.total} perPage={data.requests.per_page} />
</div>

<FormDialog
	bind:open
	title={m.req_reject()}
	description={rejecting ? undefined : m.req_selected({ count: selected.length })}
	onsubmit={reject}
>
	<Field.Field>
		<Field.FieldLabel for="rq-reason">{m.req_reason()}</Field.FieldLabel>
		<Input id="rq-reason" required bind:value={reason} />
		<Field.FieldDescription>{m.req_reason_hint()}</Field.FieldDescription>
	</Field.Field>
</FormDialog>

<ConfirmDialog bind:confirmation />
