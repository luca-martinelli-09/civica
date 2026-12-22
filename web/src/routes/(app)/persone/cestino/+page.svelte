<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import { batch } from '#lib/batch.js';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	type Person = PageProps['data']['trash'][number];
	type Org = PageProps['data']['organizations'][number];
	const columns: Column<Person>[] = [
		{ label: m.people_name(), cell: nameCell, primary: true },
		{ label: m.trash_col_deleted(), cell: deletedCell }
	];
	const orgColumns: Column<Org>[] = [
		{ label: m.org_name(), cell: orgNameCell, primary: true },
		{ label: m.trash_col_deleted(), cell: deletedCell }
	];

	// in blocco: persone e organizzazioni spuntate insieme
	let people = $state<string[]>([]);
	let orgs = $state<string[]>([]);
	const picked = $derived(people.length + orgs.length);
	let confirmation = $state<Confirmation | null>(null);
	const restoreSelected = () =>
		(confirmation = {
			title: m.trash_restore(),
			detail: m.trash_selected({ count: picked }),
			action: m.trash_restore(),
			run: async () => {
				await batch(
					'/trash/restorations',
					{ person_ids: people, organization_ids: orgs } satisfies Schemas['TrashRestoration'],
					async (ids) => {
						people = people.filter((id) => ids.includes(id));
						orgs = orgs.filter((id) => ids.includes(id));
						await reload();
					}
				);
				people = [];
				orgs = [];
			}
		});

	const restore = (name: string, path: string) =>
		(confirmation = {
			title: m.trash_restore(),
			detail: name,
			action: m.trash_restore(),
			run: () => api(path, { method: 'POST' })
		});
</script>

<svelte:head>
	<title>{m.trash_title()} · {data.site.name}</title>
</svelte:head>

<PageHeader
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=persone` }]}
	title={m.trash_title()}
	description={m.trash_description()}
/>

{#snippet nameCell(person: Person)}
	<a
		class="font-medium underline-offset-4 hover:underline"
		href={resolve('/(app)/persone/[id]', { id: person.id })}
		>{person.last_name} {person.first_name}</a
	>
{/snippet}
{#snippet orgNameCell(o: Org)}
	<a
		class="font-medium underline-offset-4 hover:underline"
		href={resolve('/(app)/organizzazioni/[id]', { id: o.id })}>{o.name}</a
	>
{/snippet}
{#snippet deletedCell(row: Person | Org)}
	{m.trash_deleted({
		date: date(row.deleted_at),
		by: row.deleted_by ?? '—',
		until: date(row.restorable_until)
	})}
{/snippet}
<!-- l'unica azione della riga, quella che la riporta in vita -->
{#snippet menu(person: Person)}
	<Button
		variant="outline"
		size="sm"
		onclick={() =>
			restore(`${person.first_name} ${person.last_name}`, `/persons/${person.id}/restoration`)}
	>
		{m.trash_restore()}
	</Button>
{/snippet}
{#snippet orgMenu(o: Org)}
	<Button
		variant="outline"
		size="sm"
		onclick={() => restore(o.name, `/organizations/${o.id}/restoration`)}
	>
		{m.trash_restore()}
	</Button>
{/snippet}

<div class="flex flex-col gap-6">
	<PageSection bare title={m.nav_people()} count={data.trash.length}>
		<DataTable
			rows={data.trash}
			key={(p) => p.id}
			label={m.nav_people()}
			{columns}
			{menu}
			empty={{ title: m.trash_empty(), icon: Trash2Icon }}
			bind:selected={people}
		/>
	</PageSection>

	<PageSection bare title={m.nav_organizations()} count={data.organizations.length}>
		<DataTable
			rows={data.organizations}
			key={(o) => o.id}
			label={m.nav_organizations()}
			columns={orgColumns}
			menu={orgMenu}
			empty={{ title: m.trash_empty(), icon: Trash2Icon }}
			bind:selected={orgs}
		/>
	</PageSection>
</div>

<SelectionBar
	count={picked}
	label={m.trash_selected({ count: picked })}
	onclear={() => ((people = []), (orgs = []))}
>
	<Button size="sm" onclick={restoreSelected}>{m.trash_restore()}</Button>
</SelectionBar>

<ConfirmDialog bind:confirmation />
