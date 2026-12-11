<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let error = $state<string | null>(null);
	type Person = PageProps['data']['trash'][number];
	const columns: Column<Person>[] = [
		{ label: m.people_name(), cell: nameCell, primary: true },
		{ label: m.trash_col_deleted(), cell: deletedCell }
	];

	async function restore(id: string) {
		error = null;
		try {
			await api(`/persons/${id}/restore`, { method: 'POST' });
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
{#snippet deletedCell(person: Person)}
	{m.trash_deleted({
		date: date(person.deleted_at),
		by: person.deleted_by ?? '—',
		until: date(person.restorable_until)
	})}
{/snippet}
{#snippet menu(person: Person)}
	<!-- l'unica azione della riga, quella che la riporta in vita -->
	<Button variant="outline" size="sm" onclick={() => restore(person.id)}>
		{m.trash_restore()}
	</Button>
{/snippet}

<DataTable
	rows={data.trash}
	key={(p) => p.id}
	label={m.trash_title()}
	{columns}
	{menu}
	empty={{ title: m.trash_empty(), icon: Trash2Icon }}
/>
