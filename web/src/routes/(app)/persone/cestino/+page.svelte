<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let error = $state<string | null>(null);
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

	async function restore(path: string) {
		error = null;
		try {
			await api(path, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<svelte:head>
	<title>{m.trash_title()} · {m.app_name()}</title>
</svelte:head>

<PageHeader
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=persone` }]}
	title={m.trash_title()}
	description={m.trash_description()}
/>

{#if error}<ErrorAlert message={error} />{/if}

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
	<Button variant="outline" size="sm" onclick={() => restore(`/persons/${person.id}/restoration`)}>
		{m.trash_restore()}
	</Button>
{/snippet}
{#snippet orgMenu(o: Org)}
	<Button variant="outline" size="sm" onclick={() => restore(`/organizations/${o.id}/restoration`)}>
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
		/>
	</PageSection>
</div>
