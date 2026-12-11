<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import CopyIcon from '@lucide/svelte/icons/copy';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import TagIcon from '@lucide/svelte/icons/tag';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import UploadIcon from '@lucide/svelte/icons/upload';
	import UserIcon from '@lucide/svelte/icons/user';
	import Chip from '#lib/components/app/chip.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import type { FilterField } from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Schemas } from '#lib/api.js';
	import type { PageProps } from './$types';
	import OrgList from './org-list.svelte';
	import PeopleList from './people-list.svelte';

	let { data }: PageProps = $props();
	type Party = Schemas['PartyRow'];

	// il tipo (persone, organizzazioni) è il filtro rapido; l'ordine solo per le persone
	const kindField: FilterField = {
		key: 'tipo',
		label: m.parties_kind(),
		kind: 'select',
		options: [
			{ value: 'persone', label: m.nav_people() },
			{ value: 'organizzazioni', label: m.nav_organizations() }
		]
	};
	const sorts: [string, string][] = [
		['last_name', m.people_name()],
		['birth_date', m.people_birth_date()],
		['city', m.people_city()]
	];
	const sortField: FilterField = {
		key: 'sort',
		label: m.people_sort(),
		kind: 'select',
		options: sorts.flatMap(([value, label]) => [
			{ value, label: `${label} ↑` },
			{ value: `-${value}`, label: `${label} ↓` }
		])
	};
	const fields = $derived(data.people ? [sortField] : []);
	const searchLabel = $derived(
		data.people ? m.people_search() : data.organizations ? m.orgs_search() : m.parties_search()
	);

	// per la lista vuota conta solo la ricerca: il tipo e l'ordine non nascondono niente
	const searching = $derived(!!page.url.searchParams.get('q'));
	function clearSearch() {
		const q = new URLSearchParams(page.url.search); // eslint-disable-line svelte/prefer-svelte-reactivity
		q.delete('q');
		q.delete('pagina');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${q}`, { reset: false, replace: true });
	}

	// la scheda resta quella del tipo: persona o organizzazione
	const href = (p: Party) =>
		p.kind === 'organization'
			? resolve('/(app)/organizzazioni/[id]', { id: p.id })
			: resolve('/(app)/persone/[id]', { id: p.id });

	const columns: Column<Party>[] = [
		{ label: m.people_name(), cell: nameCell, primary: true },
		{ label: m.parties_kind(), cell: kindCell, from: 'lg' },
		{ label: m.people_tax_code(), cell: taxCell, from: 'lg', has: (p) => !!p.tax_code },
		{ label: m.people_contacts(), cell: contactsCell, has: (p) => !!(p.email || p.phone) }
	];

	// la pagina: le liste di persone e di «Tutti» sono a pagine
	const paged = $derived(data.people ?? data.parties);
	const current = $derived(Math.max(1, Number(page.url.searchParams.get('pagina')) || 1));
	const pages = $derived(paged ? Math.max(1, Math.ceil(paged.total / paged.per_page)) : 1);
	const from = $derived(!paged || paged.total === 0 ? 0 : (current - 1) * paged.per_page + 1);
	const to = $derived(paged ? Math.min(paged.total, current * paged.per_page) : 0);
	function go(n: number) {
		const q = new URLSearchParams(page.url.search); // eslint-disable-line svelte/prefer-svelte-reactivity
		if (n > 1) q.set('pagina', String(n));
		else q.delete('pagina');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${q}`, { reset: false, replace: true });
	}
</script>

<svelte:head>
	<title>{m.nav_parties()} · {m.app_name()}</title>
</svelte:head>

{#snippet nameCell(p: Party)}
	<span class="flex items-center gap-2">
		<PersonAvatar
			person={{ name: p.display_name, photo_url: p.photo_url }}
			size={24}
			class={p.kind === 'organization' ? 'rounded-md' : ''}
		/>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
		<a class="font-semibold underline-offset-4 hover:underline" href={href(p)}>{p.display_name}</a>
	</span>
{/snippet}
{#snippet kindCell(p: Party)}
	<span class="flex items-center gap-1.5 text-muted-foreground">
		{#if p.kind === 'organization'}
			<Building2Icon class="size-4" aria-hidden="true" />{m.parties_organization()}
		{:else}
			<UserIcon class="size-4" aria-hidden="true" />{m.parties_person()}
		{/if}
	</span>
{/snippet}
{#snippet taxCell(p: Party)}
	{#if p.tax_code}<Chip tone="muted" class="font-mono">{p.tax_code}</Chip>{/if}
{/snippet}
{#snippet contactsCell(p: Party)}
	<span class="flex flex-col leading-tight">
		{#if p.email}<span class="truncate">{p.email}</span>{/if}
		{#if p.phone}<span class="text-xs text-muted-foreground">{p.phone}</span>{/if}
	</span>
{/snippet}
{#snippet menu(p: Party)}
	<RowMenu name={p.display_name} actions={[{ label: m.row_open(), href: href(p) }]} />
{/snippet}
{#snippet createBoth()}
	<Button size="sm" href={resolve('/(app)/persone/nuova')}>
		<PlusIcon data-icon="inline-start" />
		{m.person_new()}
	</Button>
	<Button size="sm" variant="outline" href={resolve('/(app)/organizzazioni/nuova')}>
		<Building2Icon data-icon="inline-start" />
		{m.parties_new_organization()}
	</Button>
{/snippet}

<PageHeader
	title={m.nav_parties()}
	count={data.people?.total ?? data.organizations?.length ?? data.parties?.total}
>
	{#if data.people}
		<Button
			size="sm"
			variant="outline"
			href={`${resolve('/(app)/persone/etichette')}${page.url.search}`}
		>
			<TagIcon data-icon="inline-start" />
			{m.people_labels()}
		</Button>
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
	{:else if data.organizations}
		<Button size="sm" href={resolve('/(app)/organizzazioni/nuova')}>
			<PlusIcon data-icon="inline-start" />
			{m.orgs_new()}
		</Button>
	{:else}
		<DropdownMenu.Root>
			<DropdownMenu.Trigger>
				{#snippet child({ props })}
					<Button {...props} size="sm">
						<PlusIcon data-icon="inline-start" />
						{m.parties_new()}
					</Button>
				{/snippet}
			</DropdownMenu.Trigger>
			<DropdownMenu.Content align="end">
				<DropdownMenu.Item onSelect={() => goto(resolve('/(app)/persone/nuova'))}>
					<UserIcon />
					{m.person_new()}
				</DropdownMenu.Item>
				<DropdownMenu.Item onSelect={() => goto(resolve('/(app)/organizzazioni/nuova'))}>
					<Building2Icon />
					{m.parties_new_organization()}
				</DropdownMenu.Item>
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	{/if}
</PageHeader>

<FilterBar {fields} quick={kindField} search="q" {searchLabel}>
	{#snippet actions()}
		{#if data.people}
			<ExportLink list="people" params={{ q: page.url.searchParams.get('q') }} />
		{:else if !data.organizations}
			<ExportLink list="parties" label={m.exp_list_parties()} />
		{/if}
	{/snippet}
</FilterBar>

{#if data.people}
	<PeopleList people={data.people} filtered={searching} onclear={clearSearch} />
{:else if data.organizations}
	<OrgList organizations={data.organizations} filtered={searching} onclear={clearSearch} />
{:else if data.parties}
	<DataTable
		rows={data.parties.items}
		key={(p) => p.id}
		label={m.nav_parties()}
		{columns}
		{menu}
		empty={{
			title: m.parties_empty(),
			description: m.parties_empty_description(),
			action: createBoth
		}}
		filtered={searching}
		onclear={clearSearch}
	/>
{/if}

{#if paged && paged.total > 0}
	<nav class="flex items-center justify-between gap-3 text-sm" aria-label={m.table_pages()}>
		<p class="text-muted-foreground" aria-live="polite">
			{m.table_range({ from, to, total: paged.total })}
		</p>
		<div class="flex items-center gap-2">
			<Button
				variant="outline"
				size="icon-sm"
				aria-label={m.table_previous()}
				disabled={current <= 1}
				onclick={() => go(current - 1)}
			>
				<ChevronLeftIcon />
			</Button>
			<span>{m.table_page({ page: current, pages })}</span>
			<Button
				variant="outline"
				size="icon-sm"
				aria-label={m.table_next()}
				disabled={current >= pages}
				onclick={() => go(current + 1)}
			>
				<ChevronRightIcon />
			</Button>
		</div>
	</nav>
{/if}

{#if data.people}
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
{/if}
