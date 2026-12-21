<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Schemas } from '#lib/api.js';
	import BulkEditDialog, { type BulkTarget } from '#lib/components/app/bulk-edit-dialog.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { downloadCsv } from '#lib/csv.js';

	/** Le organizzazioni, con il loro elenco (`/anagrafica?tipo=organizzazioni`). */
	let {
		organizations,
		filtered,
		onclear,
		fieldGroups = [],
		lists = []
	}: {
		organizations: Schemas['Organization'][];
		filtered: boolean;
		onclear: () => void;
		/** I gruppi dei campi dell'anagrafica: quelli delle organizzazioni si cambiano in massa. */
		fieldGroups?: Schemas['FieldGroup'][];
		lists?: Schemas['OptionList'][];
	} = $props();
	type Org = Schemas['Organization'];

	// modifica in massa dei campi aggiuntivi ed esportazione delle spuntate
	let picked = $state<string[]>([]);
	let editOpen = $state(false);
	const targets = $derived<BulkTarget[]>(
		fieldGroups
			.filter((g) => g.entity !== 'person')
			.flatMap((g) => g.fields)
			.filter((f) => f.active && f.privacy_class !== 'special')
			.map((field) => ({ kind: 'custom' as const, label: field.label, field }))
	);
	function exportPicked() {
		downloadCsv('organizzazioni.csv', [
			[m.org_name(), m.orgs_kind(), m.people_tax_code(), m.bulk_export_email(), m.person_phone()],
			...organizations
				.filter((o) => picked.includes(o.id ?? ''))
				.map((o) => [
					o.name,
					o.kind ?? '',
					o.tax_code || o.vat_number || '',
					o.email ?? '',
					o.phone ?? ''
				])
		]);
	}

	const href = (o: Org) => resolve('/(app)/organizzazioni/[id]', { id: o.id ?? '' });
	const columns: Column<Org>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true, sort: 'nome' },
		{
			label: m.orgs_kind(),
			cell: kindCell,
			has: (o) => !!o.kind,
			sort: 'tipologia'
		},
		{
			label: m.people_tax_code(),
			cell: taxCell,
			from: 'lg',
			has: (o) => !!(o.tax_code || o.vat_number)
		},
		{ label: m.people_contacts(), cell: contactsCell, has: (o) => !!(o.email || o.phone) }
	];
</script>

{#snippet nameCell(o: Org)}
	<span class="flex items-center gap-2">
		<PersonAvatar person={o} size={24} />
		<a class="font-semibold underline-offset-4 hover:underline" href={href(o)}>{o.name}</a>
	</span>
{/snippet}
{#snippet kindCell(o: Org)}{o.kind ?? ''}{/snippet}
{#snippet taxCell(o: Org)}<span class="font-mono text-xs">{o.tax_code || o.vat_number || ''}</span
	>{/snippet}
{#snippet contactsCell(o: Org)}
	<span class="text-muted-foreground">{[o.email, o.phone].filter(Boolean).join(' · ')}</span>
{/snippet}
{#snippet menu(o: Org)}
	<RowMenu name={o.name} actions={[{ label: m.row_open(), href: href(o) }]} />
{/snippet}
{#snippet create()}
	<Button size="sm" variant="outline" href={resolve('/(app)/organizzazioni/nuova')}>
		<PlusIcon data-icon="inline-start" />
		{m.orgs_new()}
	</Button>
{/snippet}

<DataTable
	rows={organizations}
	key={(o) => o.id ?? ''}
	label={m.nav_organizations()}
	{columns}
	{menu}
	empty={{ title: m.orgs_none(), action: create }}
	{filtered}
	{onclear}
	defaultSort="nome"
	bind:selected={picked}
/>

<SelectionBar
	count={picked.length}
	label={m.orgs_selected({ count: picked.length })}
	onclear={() => (picked = [])}
>
	<Button size="sm" disabled={targets.length === 0} onclick={() => (editOpen = true)}>
		{m.bulk_edit()}
	</Button>
	<Button size="sm" variant="outline" onclick={exportPicked}>{m.bulk_export()}</Button>
</SelectionBar>

<BulkEditDialog
	bind:open={editOpen}
	entity="organizations"
	ids={picked}
	{targets}
	{lists}
	onreselect={(ids) => (picked = ids)}
/>
