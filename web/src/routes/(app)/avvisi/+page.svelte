<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { period } from '#lib/announcements.js';
	import { api, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RichText from '#lib/components/app/rich-text.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Gli avvisi, per email o solo nell'area riservata, dal più recente; il testo si apre sotto la riga. */
	let { data }: PageProps = $props();
	type A = Schemas['Announcement'];
	const create = resolve('/(app)/avvisi/nuovo');
	const open = (a: A) => resolve('/(app)/avvisi/[id]', { id: a.id });
	const columns: Column<A>[] = [
		{ label: m.an_heading(), cell: titleCell, primary: true },
		{ label: m.an_channel(), cell: channelCell },
		{ label: m.an_to(), cell: toCell },
		{ label: m.an_people(), cell: peopleCell, right: true },
		{ label: m.an_emails(), cell: emailsCell, right: true, from: 'lg', has: (a) => a.send_email },
		{ label: m.an_period_label(), cell: periodCell, has: (a) => !!period(a) },
		{ label: m.an_sent_by(), cell: byCell, from: 'xl' },
		{ label: m.an_sent_at(), cell: atCell }
	];
</script>

{#snippet titleCell(a: A)}
	<span class="flex flex-wrap items-center gap-x-2 gap-y-1">
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
		<a class="font-medium underline-offset-4 hover:underline" href={open(a)}>{a.title}</a>
		{#if a.featured}<Chip>{m.an_featured_chip()}</Chip>{/if}
	</span>
{/snippet}
{#snippet channelCell(a: A)}
	<Chip tone="muted">{a.send_email ? m.an_channel_email_short() : m.an_channel_portal()}</Chip>
{/snippet}
{#snippet periodCell(a: A)}{period(a) || '—'}{/snippet}
{#snippet menu(a: A)}
	<RowMenu
		name={a.title}
		actions={[{ label: m.edit(), href: open(a) }]}
		remove={a.send_email
			? undefined
			: {
					run: () => api(`/announcements/${a.id}`, { method: 'DELETE' }),
					hint: m.an_delete_hint()
				}}
	/>
{/snippet}
{#snippet toCell(a: A)}
	{a.audience_kind === 'all' ? m.an_all_short() : (a.audience_name ?? '—')}
{/snippet}
{#snippet peopleCell(a: A)}{a.people}{/snippet}
{#snippet emailsCell(a: A)}{a.send_email ? a.emails : '—'}{/snippet}
{#snippet byCell(a: A)}{a.sent_by ?? '—'}{/snippet}
{#snippet atCell(a: A)}{dateTime(a.created_at)}{/snippet}
{#snippet details(a: A)}<RichText html={a.body} class="max-w-4xl" />{/snippet}
{#snippet newButton()}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<Button size="sm" href={create}><PlusIcon data-icon="inline-start" />{m.an_new()}</Button>
{/snippet}

<svelte:head><title>{m.nav_announcements()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.nav_announcements()} description={m.an_description()}>
	{@render newButton()}
</PageHeader>

<DataTable
	rows={data.announcements}
	key={(a) => a.id}
	label={m.nav_announcements()}
	{columns}
	{details}
	{menu}
	href={open}
	empty={{ title: m.an_none(), description: m.an_none_hint() }}
/>
