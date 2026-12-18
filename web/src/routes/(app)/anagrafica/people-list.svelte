<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Chip from '#lib/components/app/chip.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Schemas } from '#lib/api.js';
	import BulkEditDialog, { type BulkTarget } from '#lib/components/app/bulk-edit-dialog.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { allPages } from '#lib/filters.js';
	import { apiFilters } from './filters.js';

	/** Le persone, con le colonne e le azioni del loro elenco (`/anagrafica?tipo=persone`). */
	let {
		people,
		filtered,
		onclear,
		fieldGroups = [],
		lists = []
	}: {
		people: Schemas['Page_PersonRow'];
		filtered: boolean;
		onclear: () => void;
		/** I gruppi dei campi dell'anagrafica: quelli delle persone si cambiano in massa. */
		fieldGroups?: Schemas['FieldGroup'][];
		lists?: Schemas['OptionList'][];
	} = $props();
	type Person = Schemas['PersonRow'];

	// modifica in massa dei campi aggiuntivi, anche su tutte le pagine dei filtri
	let picked = $state<string[]>([]);
	let editOpen = $state(false);
	const query = $derived(apiFilters(new URL(page.url.href)).toString());
	let lastQuery = '';
	$effect(() => {
		if (query === lastQuery) return;
		lastQuery = query;
		picked = [];
	});
	async function pickAll() {
		picked = (await allPages<Person>(`/persons?${query}`)).map((p) => p.id);
	}
	// niente dati particolari: si scrivono solo dalla scheda
	const targets = $derived<BulkTarget[]>(
		fieldGroups
			.filter((g) => g.entity !== 'organization')
			.flatMap((g) => g.fields)
			.filter((f) => f.active && f.privacy_class !== 'special')
			.map((field) => ({ kind: 'custom', label: field.label, field }))
	);
	// le schede seguono la ricerca e l'ordine dell'elenco
	const withSearch = (path: string) => `${path}${page.url.search}`;

	const columns: Column<Person>[] = [
		{ label: m.people_name(), cell: nameCell, primary: true, sort: 'nome' },
		{
			label: m.people_birth_date(),
			cell: birthCell,
			from: 'lg',
			has: (p) => !!p.birth_date,
			sort: 'nascita'
		},
		{ label: m.people_tax_code(), cell: taxCell, from: 'lg', has: (p) => !!p.tax_code },
		{ label: m.people_contacts(), cell: contactsCell, has: (p) => !!(p.email || p.phone) },
		{ label: m.people_city(), cell: cityCell, from: 'xl', has: (p) => !!p.city, sort: 'comune' }
	];
	const personHref = (id: string) => withSearch(resolve('/(app)/persone/[id]', { id }));

	// «Nuova persona» da tastiera, come suggerito nella barra di stato
	function onkeydown(e: KeyboardEvent) {
		if (e.altKey && e.shiftKey && e.code === 'KeyN') {
			e.preventDefault();
			goto(resolve('/(app)/persone/nuova'));
		}
	}
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- withSearch parte da resolve() -->
<svelte:window {onkeydown} />

{#snippet nameCell(person: Person)}
	<span class="flex flex-wrap items-center gap-2">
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
{/snippet}
{#snippet birthCell(person: Person)}
	{person.birth_date ? date(person.birth_date) : ''}
{/snippet}
{#snippet taxCell(person: Person)}
	{#if person.tax_code}<Chip tone="muted" class="font-mono">{person.tax_code}</Chip>{/if}
{/snippet}
{#snippet contactsCell(person: Person)}
	<span class="flex min-w-0 flex-col leading-tight">
		{#if person.email}<span class="truncate">{person.email}</span>{/if}
		{#if person.phone}<span class="text-xs text-muted-foreground">{person.phone}</span>{/if}
	</span>
{/snippet}
{#snippet cityCell(person: Person)}{person.city ?? ''}{/snippet}
{#snippet menu(person: Person)}
	<RowMenu
		name={`${person.last_name} ${person.first_name}`}
		actions={[{ label: m.row_open(), href: personHref(person.id) }]}
	/>
{/snippet}
{#snippet create()}
	<Button size="sm" variant="outline" href={resolve('/(app)/persone/nuova')}>
		<PlusIcon data-icon="inline-start" />
		{m.person_new()}
	</Button>
{/snippet}

<DataTable
	rows={people.items}
	key={(p) => p.id}
	label={m.nav_people()}
	{columns}
	{menu}
	bind:selected={picked}
	paged
	name={(p) => `${p.last_name} ${p.first_name}`}
	empty={{
		title: m.people_none(),
		description: m.people_empty_description(),
		action: create
	}}
	{filtered}
	{onclear}
	defaultSort="nome"
/>

<SelectionBar
	count={picked.length}
	label={m.bulk_people_selected({ count: picked.length })}
	onclear={() => (picked = [])}
	total={people.total}
	onall={pickAll}
>
	<Button size="sm" disabled={targets.length === 0} onclick={() => (editOpen = true)}>
		{m.bulk_edit()}
	</Button>
</SelectionBar>

<BulkEditDialog
	bind:open={editOpen}
	entity="persons"
	ids={picked}
	{targets}
	{lists}
	onreselect={(ids) => (picked = ids)}
/>
