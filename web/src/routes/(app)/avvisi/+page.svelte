<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import type { Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Gli avvisi inviati per email, dal più recente; il testo si apre sotto la riga. */
	let { data }: PageProps = $props();
	type A = Schemas['Announcement'];
	const create = resolve('/(app)/avvisi/nuovo');
	const columns: Column<A>[] = [
		{ label: m.an_title(), cell: titleCell, primary: true },
		{ label: m.an_to(), cell: toCell },
		{ label: m.an_people(), cell: peopleCell, right: true },
		{ label: m.an_emails(), cell: emailsCell, right: true },
		{ label: m.an_sent_by(), cell: byCell },
		{ label: m.an_sent_at(), cell: atCell }
	];
</script>

{#snippet titleCell(a: A)}<span class="font-medium">{a.title}</span>{/snippet}
{#snippet toCell(a: A)}
	{a.audience_kind === 'all' ? m.an_all_short() : (a.audience_name ?? '—')}
{/snippet}
{#snippet peopleCell(a: A)}{a.people}{/snippet}
{#snippet emailsCell(a: A)}{a.emails}{/snippet}
{#snippet byCell(a: A)}{a.sent_by ?? '—'}{/snippet}
{#snippet atCell(a: A)}{dateTime(a.created_at)}{/snippet}
{#snippet details(a: A)}<p class="max-w-prose text-sm whitespace-pre-line">{a.body}</p>{/snippet}
{#snippet newButton()}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<Button size="sm" href={create}><PlusIcon data-icon="inline-start" />{m.an_new()}</Button>
{/snippet}

<svelte:head><title>{m.nav_announcements()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.nav_announcements()} description={m.an_description()}>
	{@render newButton()}
</PageHeader>

<DataTable
	rows={data.announcements}
	key={(a) => a.id}
	label={m.nav_announcements()}
	{columns}
	{details}
	empty={{ title: m.an_none(), description: m.an_none_hint() }}
/>
