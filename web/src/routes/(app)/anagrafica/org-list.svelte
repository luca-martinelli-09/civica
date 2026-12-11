<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Schemas } from '#lib/api.js';

	/** Le organizzazioni, con il loro elenco (`/anagrafica?tipo=organizzazioni`). */
	let {
		organizations,
		filtered,
		onclear
	}: { organizations: Schemas['Organization'][]; filtered: boolean; onclear: () => void } =
		$props();
	type Org = Schemas['Organization'];

	const href = (o: Org) => resolve('/(app)/organizzazioni/[id]', { id: o.id ?? '' });
	const columns: Column<Org>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true, sort: 'nome', value: (o) => o.name },
		{
			label: m.orgs_kind(),
			cell: kindCell,
			has: (o) => !!o.kind,
			sort: 'tipologia',
			value: (o) => o.kind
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
/>
