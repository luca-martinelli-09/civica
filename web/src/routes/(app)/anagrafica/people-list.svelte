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
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Schemas } from '#lib/api.js';

	/** Le persone, con le colonne e le azioni del loro elenco (`/anagrafica?tipo=persone`). */
	let {
		people,
		filtered,
		onclear
	}: { people: Schemas['Page_PersonRow']; filtered: boolean; onclear: () => void } = $props();
	type Person = Schemas['PersonRow'];
	// le schede seguono la ricerca e l'ordine dell'elenco
	const withSearch = (path: string) => `${path}${page.url.search}`;

	const columns: Column<Person>[] = [
		{ label: m.people_name(), cell: nameCell, primary: true },
		{ label: m.people_birth_date(), cell: birthCell, from: 'lg', has: (p) => !!p.birth_date },
		{ label: m.people_tax_code(), cell: taxCell, from: 'lg', has: (p) => !!p.tax_code },
		{ label: m.people_contacts(), cell: contactsCell, has: (p) => !!(p.email || p.phone) },
		{ label: m.people_city(), cell: cityCell, from: 'xl', has: (p) => !!p.city }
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
	{person.birth_date ? date.format(new Date(person.birth_date)) : ''}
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
	<Button size="sm" href={resolve('/(app)/persone/nuova')}>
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
	empty={{
		title: m.people_none(),
		description: m.people_empty_description(),
		action: create
	}}
	{filtered}
	{onclear}
/>
