<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import TagIcon from '@lucide/svelte/icons/tag';
	import { page } from '$app/state';
	import { Button } from '#lib/components/ui/button/index.js';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import DocumentLight from '#lib/components/person/document-light.svelte';
	import DataTable, { type Column } from '#lib/components/data-table/data-table.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	// le etichette seguono la ricerca e l'ordine dell'elenco
	const labelsHref = $derived(`${resolve('/(app)/persone/etichette')}${page.url.search}`);

	const columns: Column[] = [
		{ key: 'name', label: m.people_name(), sort: 'last_name' },
		{ key: 'birth_date', label: m.people_birth_date(), sort: 'birth_date', wide: true },
		{ key: 'tax_code', label: m.people_tax_code(), wide: true },
		{ key: 'contacts', label: m.people_contacts() },
		{ key: 'city', label: m.people_city(), sort: 'city', wide: true }
	];
	const date = new Intl.DateTimeFormat(getLocale(), { dateStyle: 'short' });
</script>

<svelte:head>
	<title>{m.nav_people()} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.nav_people()}</h1>
		<p class="text-muted-foreground">{m.people_description()}</p>
	</div>
	<div class="flex flex-wrap gap-2">
		<Button variant="ghost" href={resolve('/(app)/persone/doppioni')}>{m.dup_title()}</Button>
		<Button variant="ghost" href={resolve('/(app)/persone/cestino')}>{m.trash_title()}</Button>
		<Button variant="ghost" href={resolve('/(app)/persone/importa')}>{m.import_title()}</Button>
		<Button variant="outline" href={labelsHref}>
			<TagIcon data-icon="inline-start" />
			{m.people_labels()}
		</Button>
		<ExportLink list="people" params={{ q: page.url.searchParams.get('q') }} />
		<Button href={resolve('/(app)/persone/nuova')}>
			<PlusIcon data-icon="inline-start" />
			{m.person_new()}
		</Button>
	</div>
</header>

<DataTable
	{columns}
	rows={data.people.items}
	total={data.people.total}
	perPage={data.people.per_page}
	rowKey={(person) => person.id}
	searchLabel={m.people_search()}
	emptyTitle={m.people_empty()}
	emptyDescription={m.people_empty_description()}
>
	{#snippet cell(person, column)}
		{#if column.key === 'name'}
			<div class="flex items-center gap-2">
				<PersonAvatar {person} size={28} />
				<a
					class="font-medium underline-offset-4 hover:underline"
					href={resolve('/(app)/persone/[id]', { id: person.id })}
					>{person.last_name} {person.first_name}</a
				>
				<DocumentLight light={person.document_light} />
			</div>
		{:else if column.key === 'birth_date'}
			{person.birth_date ? date.format(new Date(person.birth_date)) : ''}
		{:else if column.key === 'tax_code'}
			<span class="font-mono text-xs">{person.tax_code ?? ''}</span>
		{:else if column.key === 'contacts'}
			<div class="flex flex-col">
				{#if person.email}<span class="truncate">{person.email}</span>{/if}
				{#if person.phone}<span class="text-muted-foreground">{person.phone}</span>{/if}
			</div>
		{:else if column.key === 'city'}
			{person.city ?? ''}
		{/if}
	{/snippet}
</DataTable>
