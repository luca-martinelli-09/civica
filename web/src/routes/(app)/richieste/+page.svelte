<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Richieste di documenti dal portale: si approvano (nasce l'attestato) o si respingono. */
	let { data }: PageProps = $props();

	let error = $state<string | null>(null);
	const statuses: Record<string, () => string> = {
		requested: m.req_status_requested,
		approved: m.req_status_approved,
		rejected: m.req_status_rejected
	};
	async function approve(id: string) {
		error = null;
		try {
			await api(`/document-requests/${id}/decision`, {
				method: 'POST',
				body: { approve: true, reason: null } satisfies Schemas['DocumentRequestDecision']
			});
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		}
	}
	let rejecting = $state('');
	let open = $state(false);
	let reason = $state('');
	const reject = () =>
		api(`/document-requests/${rejecting}/decision`, {
			method: 'POST',
			body: { approve: false, reason } satisfies Schemas['DocumentRequestDecision']
		});

	// ricerca e stato nell'indirizzo; si filtrano le richieste già caricate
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
	const day = (iso: string) => new Date(iso).toLocaleDateString('sv');
	const listed = $derived(
		data.requests.filter((r) => {
			const search = q.get('cerca')?.trim().toLowerCase();
			return (
				(!q.get('stato') || r.status === q.get('stato')) &&
				(!q.get('documento') ||
					(q.get('documento') === 'tax_summary') === (r.kind === 'tax_summary')) &&
				(!q.get('dal') || day(r.created_at) >= q.get('dal')!) &&
				(!q.get('al') || day(r.created_at) <= q.get('al')!) &&
				(!search || r.person_name.toLowerCase().includes(search))
			);
		})
	);
	function clearFilters() {
		const next = cleared(q, fields, ['cerca']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}

	const columns = $derived<Column<Schemas['DocumentRequest']>[]>([
		{
			label: m.gov_person(),
			cell: person,
			primary: true,
			sort: 'persona',
			value: (r) => r.person_name
		},
		{ label: m.req_kind(), cell: kind },
		{ label: m.req_date(), cell: created, sort: 'data', value: (r) => r.created_at },
		{
			label: m.req_status(),
			cell: status,
			end: true,
			sort: 'stato',
			value: (r) => statuses[r.status]?.() ?? r.status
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
				{ label: m.req_approve(), onselect: () => approve(r.id) },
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

<svelte:head><title>{m.req_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.req_title()} count={listed.length} description={m.req_description()} />

{#if error}<ErrorAlert message={error} />{/if}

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
		onclear={clearFilters}
	/>
</div>

<FormDialog bind:open title={m.req_reject()} onsubmit={reject}>
	<Field.Field>
		<Field.FieldLabel for="rq-reason">{m.req_reason()}</Field.FieldLabel>
		<Input id="rq-reason" required bind:value={reason} />
		<Field.FieldDescription>{m.req_reason_hint()}</Field.FieldDescription>
	</Field.Field>
</FormDialog>
