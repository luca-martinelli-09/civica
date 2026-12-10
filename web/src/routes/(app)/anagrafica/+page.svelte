<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import UserIcon from '@lucide/svelte/icons/user';
	import Chip from '#lib/components/app/chip.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import DataTable, { type Column } from '#lib/components/data-table/data-table.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Schemas } from '#lib/api.js';
	import type { PageProps } from './$types';
	import OrgList from './org-list.svelte';
	import PeopleList from './people-list.svelte';

	let { data }: PageProps = $props();

	const columns: Column[] = [
		{ key: 'name', label: m.people_name() },
		{ key: 'kind', label: m.parties_kind(), wide: true },
		{ key: 'tax_code', label: m.people_tax_code(), wide: true },
		{ key: 'contacts', label: m.people_contacts() }
	];
	const filters = [
		{ tipo: null, label: m.parties_all },
		{ tipo: 'persone', label: m.nav_people },
		{ tipo: 'organizzazioni', label: m.nav_organizations }
	] as const;
	const current = $derived(page.url.searchParams.get('tipo'));

	// la scheda resta quella del tipo: persona o organizzazione
	const href = (p: Schemas['PartyRow']) =>
		p.kind === 'organization'
			? resolve('/(app)/organizzazioni/[id]', { id: p.id })
			: resolve('/(app)/persone/[id]', { id: p.id });

	function filter(tipo: string | null) {
		const url = new URL(page.url.href);
		if (tipo) url.searchParams.set('tipo', tipo);
		else url.searchParams.delete('tipo');
		url.searchParams.delete('page');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- stessa pagina, cambiano solo i parametri
		goto(url.pathname + url.search, { reset: false, replace: true });
	}
</script>

<svelte:head>
	<title>{m.nav_parties()} · {m.app_name()}</title>
</svelte:head>

<PageHeader
	title={m.nav_parties()}
	count={data.people?.total ?? data.organizations?.length ?? data.parties?.total}
>
	<ExportLink list="parties" label={m.exp_list_parties()} />
</PageHeader>

<div role="group" aria-label={m.parties_kind()} class="flex w-fit rounded-md border p-0.5">
	{#each filters as f (f.label)}
		<Button
			size="sm"
			variant={current === f.tipo ? 'secondary' : 'ghost'}
			aria-pressed={current === f.tipo}
			onclick={() => filter(f.tipo)}
		>
			{f.label()}
		</Button>
	{/each}
</div>

{#if data.people}
	<PeopleList people={data.people} />
{:else if data.organizations}
	<OrgList search={data.q} organizations={data.organizations} />
{:else if data.parties}
	<DataTable
		{columns}
		rows={data.parties.items}
		total={data.parties.total}
		perPage={data.parties.per_page}
		rowKey={(p) => p.id}
		rowHref={href}
		searchLabel={m.parties_search()}
		emptyTitle={m.parties_empty()}
		emptyDescription={m.parties_empty_description()}
	>
		{#snippet actions()}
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
		{/snippet}
		{#snippet cell(p, column)}
			{#if column.key === 'name'}
				<span class="flex items-center gap-2">
					<PersonAvatar
						person={{ name: p.display_name, photo_url: p.photo_url }}
						size={24}
						class={p.kind === 'organization' ? 'rounded-md' : ''}
					/>
					<a class="font-semibold underline-offset-4 hover:underline" href={href(p)}
						>{p.display_name}</a
					>
				</span>
			{:else if column.key === 'kind'}
				<span class="flex items-center gap-1.5 text-muted-foreground">
					{#if p.kind === 'organization'}
						<Building2Icon class="size-4" aria-hidden="true" />{m.parties_organization()}
					{:else}
						<UserIcon class="size-4" aria-hidden="true" />{m.parties_person()}
					{/if}
				</span>
			{:else if column.key === 'tax_code'}
				{#if p.tax_code}<Chip tone="muted" class="font-mono">{p.tax_code}</Chip>{/if}
			{:else if column.key === 'contacts'}
				<span class="flex flex-col leading-tight">
					{#if p.email}<span class="truncate">{p.email}</span>{/if}
					{#if p.phone}<span class="text-xs text-muted-foreground">{p.phone}</span>{/if}
				</span>
			{/if}
		{/snippet}
	</DataTable>
{/if}
