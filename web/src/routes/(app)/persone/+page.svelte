<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CopyIcon from '@lucide/svelte/icons/copy';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import TagIcon from '@lucide/svelte/icons/tag';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import UploadIcon from '@lucide/svelte/icons/upload';
	import Chip from '#lib/components/app/chip.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import DataTable, { type Column } from '#lib/components/data-table/data-table.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	// etichette e schede seguono la ricerca e l'ordine dell'elenco
	const withSearch = (path: string) => `${path}${page.url.search}`;

	const columns: Column[] = [
		{ key: 'name', label: m.people_name(), sort: 'last_name' },
		{ key: 'birth_date', label: m.people_birth_date(), sort: 'birth_date', wide: true },
		{ key: 'tax_code', label: m.people_tax_code(), wide: true },
		{ key: 'contacts', label: m.people_contacts() },
		{ key: 'city', label: m.people_city(), sort: 'city', wide: true }
	];
	const date = new Intl.DateTimeFormat(getLocale(), { dateStyle: 'short' });
	const personHref = (id: string) => withSearch(resolve('/(app)/persone/[id]', { id }));

	// «Nuova persona» da tastiera, come suggerito nella barra di stato
	function onkeydown(e: KeyboardEvent) {
		if (e.altKey && e.shiftKey && e.code === 'KeyN') {
			e.preventDefault();
			goto(resolve('/(app)/persone/nuova'));
		}
	}
</script>

<svelte:head>
	<title>{m.nav_people()} · {m.app_name()}</title>
</svelte:head>

<!-- eslint-disable svelte/no-navigation-without-resolve -- withSearch parte da resolve() -->
<svelte:window {onkeydown} />

<PageHeader title={m.nav_people()} count={data.people.total} />

<DataTable
	{columns}
	rows={data.people.items}
	total={data.people.total}
	perPage={data.people.per_page}
	rowKey={(person) => person.id}
	rowHref={(person) => personHref(person.id)}
	searchLabel={m.people_search()}
	emptyTitle={m.people_empty()}
	emptyDescription={m.people_empty_description()}
>
	{#snippet emptyAction()}
		<Button size="sm" href={resolve('/(app)/persone/nuova')}>
			<PlusIcon data-icon="inline-start" />
			{m.person_new()}
		</Button>
	{/snippet}
	{#snippet actions()}
		<Button size="sm" variant="outline" href={withSearch(resolve('/(app)/persone/etichette'))}>
			<TagIcon data-icon="inline-start" />
			{m.people_labels()}
		</Button>
		<ExportLink list="people" params={{ q: page.url.searchParams.get('q') }} />
		<DropdownMenu.Root>
			<DropdownMenu.Trigger>
				{#snippet child({ props })}
					<Button {...props} size="icon-sm" variant="outline" aria-label={m.person_more()}>
						<EllipsisIcon />
					</Button>
				{/snippet}
			</DropdownMenu.Trigger>
			<DropdownMenu.Content align="end">
				<DropdownMenu.Item onSelect={() => goto(resolve('/(app)/persone/doppioni'))}>
					<CopyIcon />
					{m.dup_title()}
				</DropdownMenu.Item>
				<DropdownMenu.Item onSelect={() => goto(resolve('/(app)/persone/importa'))}>
					<UploadIcon />
					{m.import_title()}
				</DropdownMenu.Item>
				<DropdownMenu.Item onSelect={() => goto(resolve('/(app)/persone/cestino'))}>
					<Trash2Icon />
					{m.trash_title()}
				</DropdownMenu.Item>
			</DropdownMenu.Content>
		</DropdownMenu.Root>
		<Button size="sm" href={resolve('/(app)/persone/nuova')}>
			<PlusIcon data-icon="inline-start" />
			{m.person_new()}
		</Button>
	{/snippet}
	{#snippet cell(person, column)}
		{#if column.key === 'name'}
			<span class="flex items-center gap-2">
				<PersonAvatar {person} size={24} />
				<a class="font-semibold underline-offset-4 hover:underline" href={personHref(person.id)}
					>{person.last_name} {person.first_name}</a
				>
				{#if person.document_light === 'expired'}
					<Chip tone="danger">{m.doc_expired()}</Chip>
				{:else if person.document_light === 'expiring'}
					<Chip tone="warning">{m.doc_expiring()}</Chip>
				{/if}
			</span>
		{:else if column.key === 'birth_date'}
			{person.birth_date ? date.format(new Date(person.birth_date)) : ''}
		{:else if column.key === 'tax_code'}
			{#if person.tax_code}<Chip tone="muted" class="font-mono">{person.tax_code}</Chip>{/if}
		{:else if column.key === 'contacts'}
			<span class="flex max-w-[45vw] min-w-0 flex-col leading-tight sm:max-w-72">
				{#if person.email}<span class="truncate">{person.email}</span>{/if}
				{#if person.phone}<span class="text-xs text-muted-foreground">{person.phone}</span>{/if}
			</span>
		{:else if column.key === 'city'}
			{person.city ?? ''}
		{/if}
	{/snippet}
</DataTable>

<footer
	class="sticky bottom-0 -mx-4 mt-auto -mb-4 hidden h-9 items-center gap-4 border-t bg-surface-list px-4 text-sm text-muted-foreground sm:-mx-6 sm:-mb-6 sm:px-6 md:flex"
>
	<span class="flex items-center gap-1.5">
		{m.person_new()}
		<kbd class="rounded border bg-card px-1.5 font-mono text-xs">Alt</kbd>
		<kbd class="rounded border bg-card px-1.5 font-mono text-xs">Shift</kbd>
		<kbd class="rounded border bg-card px-1.5 font-mono text-xs">N</kbd>
	</span>
</footer>
